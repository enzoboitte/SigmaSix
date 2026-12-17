use crate::{graph::invalid, Blueprint, Damage, Game, Player, State, Stats};
use nbnetv2::{PacketWriter, Server, ServerEcsAdapter, ServerSystem, MAX_MESSAGE_SIZE};
use sigma_ecs::{Entity, Registry};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    io,
    time::Instant,
};

/// Server-only integration. Native ECS users can use Blueprint::attach directly.
pub trait Bindings: 'static
{
    fn import(&self, _reg: &mut Registry, _id: Entity) {}
    fn export(&self, _reg: &mut Registry, _id: Entity, _health: i32) {}
    fn combat(&self, _reg: &mut Registry, _players: &[Entity]) {}
}
impl Bindings for () {}

struct Driver<B>
{
    game:         Game,
    bindings:     B,
    clock:        Option<Instant>,
    state_entity: Option<Entity>,
    displays:     HashMap<u32, Display>,
}

impl Blueprint
{
    /// Automatically provision players, enforce capacity and run on each server poll.
    pub fn attach(self, server: &mut ServerEcsAdapter) -> io::Result<()>
    {
        self.attach_with(server, ())
    }
    pub fn attach_with(
        self,
        server: &mut ServerEcsAdapter,
        bindings: impl Bindings,
    ) -> io::Result<()>
    {
        if !self.screen.is_empty()
            && (self.layout.is_empty()
                || self.layout.len() > 262144
                || self.screen.len() > 255
                || self.layout.contains('\0')
                || !sigma_yaml::parse(&self.layout).is_ok_and(|doc| {
                    doc.is_map() && (doc.has("Elements") || doc.has("Label") || doc.has("Screen"))
                }))
        {
            return Err(invalid(format!("Missing, invalid or oversized UI {}. Reimport it in Blueprint or place it next to the rules file.",self.screen)));
        }
        // SigmaSix reserves 16 peer slots. rules.max caps participants only.
        if self.rules.min > 16
        {
            return Err(invalid("minimum exceeds server capacity (16)"));
        }
        server.install_system(
            16,
            Driver {
                game: self.start(),
                bindings,
                clock: None,
                state_entity: None,
                displays: HashMap::new(),
            },
        )
    }
}

#[derive(Default)]
struct Display
{
    sent_layout: bool,
    labels:      BTreeMap<String, String>,
    pending:     VecDeque<PacketWriter>,
}
impl Display
{
    fn push(&mut self, kind: u8, file: &str, id: &str, text: &str) -> io::Result<()>
    {
        let mut w = PacketWriter::new();
        if !w.write_bytes(crate::display::MAGIC)
            || !w.write_u8(kind)
            || !w.write_string(file)
            || !w.write_string(id)
            || !w.write_string(text)
            || w.data().len() > MAX_MESSAGE_SIZE
        {
            return Err(invalid("Blueprint display message exceeds network payload"));
        }
        if self.pending.len() >= 1024
        {
            return Err(invalid("Blueprint display queue full"));
        }
        self.pending.push_back(w);
        Ok(())
    }
    fn send(
        &mut self,
        peer: u32,
        network: &mut Server,
        game: &Game,
        stats: &Stats,
    ) -> io::Result<()>
    {
        let file = &game.graph.screen;
        if !self.sent_layout
        {
            let mut rest = game.graph.layout.as_str();
            while !rest.is_empty()
            {
                let mut end = rest.len().min(880);
                while !rest.is_char_boundary(end)
                {
                    end -= 1;
                }
                let (chunk, next) = rest.split_at(end);
                self.push(if next.is_empty() { 4 } else { 3 }, file, "", chunk)?;
                rest = next;
            }
            self.sent_layout = true;
        }
        for message in game.messages()
        {
            self.push(0, "", "", message)?;
        }
        if self.labels != stats.hud
        {
            let previous = std::mem::take(&mut self.labels);
            for id in previous.keys()
            {
                if !stats.hud.contains_key(id)
                {
                    self.push(2, file, id, "")?;
                }
            }
            for (id, text) in &stats.hud
            {
                if previous.get(id) != Some(text)
                {
                    self.push(1, file, id, text)?;
                }
            }
            self.labels.clone_from(&stats.hud);
        }
        self.flush(peer, network)
    }
    fn clear(&mut self, peer: u32, network: &mut Server, file: &str) -> io::Result<()>
    {
        for id in std::mem::take(&mut self.labels).keys()
        {
            self.push(2, file, id, "")?;
        }
        self.flush(peer, network)
    }
    fn flush(&mut self, peer: u32, network: &mut Server) -> io::Result<()>
    {
        while let Some(w) = self.pending.front()
        {
            if !network.send_reliable(peer, w)?
            {
                break;
            }
            self.pending.pop_front();
        }
        Ok(())
    }
}

impl<B: Bindings> ServerSystem for Driver<B>
{
    fn update(
        &mut self,
        reg: &mut Registry,
        peers: &HashMap<u32, Entity>,
        network: &mut Server,
        blocked: &mut HashSet<Entity>,
    ) -> io::Result<()>
    {
        let now = Instant::now();
        let delta = now.duration_since(self.clock.replace(now).unwrap_or(now));
        let mut ids: Vec<_> = peers.values().copied().collect();
        ids.sort_unstable();
        for id in reg.entities_with::<Player>()
        {
            if ids.binary_search(&id).is_err()
            {
                reg.remove::<Player>(id);
            }
        }
        for &id in &ids
        {
            if !reg.has::<Player>(id)
            {
                reg.add(id, Player::default());
            }
            self.bindings.import(reg, id);
        }
        if self.game.active()
        {
            let participants: Vec<_> = ids
                .iter()
                .copied()
                .filter(|id| self.game.players.contains_key(id))
                .collect();
            self.bindings.combat(reg, &participants);
        }
        let finished = self.game.state.finished;
        self.game.update(reg, delta)?;
        let state = *self.state_entity.get_or_insert_with(|| reg.create());
        if reg.try_get_untracked::<State>(state).as_deref() != Some(self.game.state())
        {
            reg.add(state, self.game.state().clone());
        }
        self.displays.retain(|peer, _| peers.contains_key(peer));
        for (&peer, &id) in peers
        {
            let hp = reg.get_untracked::<Player>(id).health;
            if !self.game.players.contains_key(&id)
            {
                if finished && !self.game.state.finished
                {
                    self.bindings.export(reg, id, hp);
                }
                // If a former participant rotates out, clear their last HUD without
                // forwarding announcements or sending new labels to spectators.
                if let Some(display) = self.displays.get_mut(&peer)
                {
                    display.clear(peer, network, &self.game.graph.screen)?;
                }
                continue;
            }
            if !self.game.state.finished && (!self.game.active() || hp == 0)
            {
                blocked.insert(id);
            }
            self.bindings.export(reg, id, hp);
            self.displays.entry(peer).or_default().send(
                peer,
                network,
                &self.game,
                &reg.get_untracked::<Stats>(id),
            )?;
        }
        Ok(())
    }
}

/// Accumulate hits until the next ECS update. The first lethal hit owns the kill.
#[doc(hidden)]
pub fn hit(reg: &mut Registry, id: Entity, owner: Entity, amount: i32)
{
    // Filter before combining simultaneous hits, so a friendly shot cannot mask enemy damage.
    if id != owner
    {
        if let (Some(a), Some(b)) = (
            reg.try_get_untracked::<Stats>(owner),
            reg.try_get_untracked::<Stats>(id),
        )
        {
            if a.team.is_some() && a.team == b.team
            {
                return;
            }
        }
    }
    let hp = reg.get_untracked::<Player>(id).health;
    if amount <= 0 || hp <= 0
    {
        return;
    }
    if let Some(hit) = reg.try_get::<Damage>(id)
    {
        if hit.amount < hp
        {
            hit.amount = hit.amount.saturating_add(amount);
            hit.attacker = Some(owner);
        }
    }
    else
    {
        reg.add(
            id,
            Damage {
                attacker: Some(owner),
                amount,
            },
        );
    }
}

/// Bind the private SigmaSix components at the call site without linking the game or raylib.
// The component types intentionally live in the binary using this macro.
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! sigmasix {
    ($server:expr,$path:expr) => {{
        use crate::components::{Collider, Player as Body, Projectile, Transform2D};
        struct SigmaSix;
        impl $crate::Bindings for SigmaSix
        {
            fn import(&self, r: &mut $crate::Registry, e: $crate::Entity)
            {
                let pos = r.try_get_untracked::<Transform2D>(e).map(|t| (t.x, t.y));
                let health = r
                    .try_get_untracked::<Body>(e)
                    .map(|b| (b.health, b.max_health));
                let p = r.get_untracked_mut::<$crate::Player>(e);
                p.position = pos;
                if let Some((hp, max)) = health
                {
                    p.health = hp;
                    p.max_health = max;
                }
            }
            fn export(&self, r: &mut $crate::Registry, e: $crate::Entity, hp: i32)
            {
                let pos = r.get_untracked::<$crate::Player>(e).position;
                if let Some((x, y)) = pos
                {
                    if r.try_get_untracked::<Transform2D>(e)
                        .is_some_and(|t| (t.x, t.y) != (x, y))
                    {
                        let t = r.get::<Transform2D>(e);
                        t.x = x;
                        t.y = y;
                    }
                }
                if r.try_get_untracked::<Body>(e)
                    .is_some_and(|b| b.health != hp)
                {
                    r.get::<Body>(e).health = hp;
                }
            }
            fn combat(&self, r: &mut $crate::Registry, players: &[$crate::Entity])
            {
                // Existing projectile contacts only process walls and enemies.
                let bounds = |r: &$crate::Registry, id| {
                    let t = r.try_get_untracked::<Transform2D>(id)?;
                    let c = r.try_get_untracked::<Collider>(id)?;
                    Some((t.x + c.offset_x, t.y + c.offset_y, c.w * 0.5, c.h * 0.5))
                };
                let mut shots = r.entities_with::<Projectile>();
                shots.sort_unstable();
                for shot in shots
                {
                    let Some((x, y, w, h)) = bounds(r, shot)
                    else
                    {
                        continue;
                    };
                    let (owner, damage) = {
                        let p = r.get_untracked::<Projectile>(shot);
                        (p.owner, p.damage)
                    };
                    if players.binary_search(&owner).is_err()
                    {
                        continue;
                    }
                    for &target in players
                    {
                        if target == owner || r.get_untracked::<$crate::Player>(target).health <= 0
                        {
                            continue;
                        }
                        let Some((tx, ty, tw, th)) = bounds(r, target)
                        else
                        {
                            continue;
                        };
                        if (x - tx).abs() <= w + tw && (y - ty).abs() <= h + th
                        {
                            $crate::hit(r, target, owner, damage);
                            r.destroy(shot);
                            break;
                        }
                    }
                }
            }
        }
        $crate::Blueprint::load($path).and_then(|bp| bp.attach_with($server, SigmaSix))
    }};
}

#[cfg(test)]
mod tests
{
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Combat(RefCell<Vec<Entity>>);
    impl Bindings for Combat
    {
        fn combat(&self, _: &mut Registry, ids: &[Entity])
        {
            self.0.replace(ids.to_vec());
        }
    }

    #[test]
    fn only_participants_fight_and_ghost_inputs_stay_free() -> io::Result<()>
    {
        let rules = r#"version: 1
name: Test
rules: {min: 2, max: 2, fastAt: 2, delay: 0, fastDelay: 0, waiting: lobby, starting: countdown, playing: playing, finished: results}
nodes:
  - {id: start, type: start}
  - {id: survivor, type: event, event: survivor}
  - {id: end, type: end}
edges:
  - {from: survivor, to: end}
"#;
        let mut driver = Driver {
            game:         Blueprint::parse(rules)?.start(),
            bindings:     Combat::default(),
            clock:        None,
            state_entity: None,
            displays:     HashMap::new(),
        };
        let mut network = Server::new(0, "test", 16)?;
        let mut r = Registry::new();
        let (a, b, late) = (r.create(), r.create(), r.create());
        let mut peers = HashMap::from([(1, a)]);
        let mut blocked = HashSet::new();
        driver.update(&mut r, &peers, &mut network, &mut blocked)?;
        assert_eq!(blocked, HashSet::from([a]));
        peers.insert(2, b);
        blocked.clear();
        driver.update(&mut r, &peers, &mut network, &mut blocked)?;
        peers.insert(3, late);
        driver.update(&mut r, &peers, &mut network, &mut blocked)?;
        assert_eq!(*driver.bindings.0.borrow(), [a, b]);
        assert!(!driver.displays.contains_key(&3));
        assert!(blocked.is_empty());
        hit(&mut r, b, a, 100);
        driver.update(&mut r, &peers, &mut network, &mut blocked)?;
        assert!(driver.game.state().finished);
        assert!(blocked.is_empty());
        assert_eq!(
            r.get_untracked::<State>(driver.state_entity.unwrap())
                .spectators,
            [late]
        );
        Ok(())
    }
}
