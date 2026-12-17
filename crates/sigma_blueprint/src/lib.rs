//! Authoritative Blueprint interpreter. See the crate README for installation.
mod display;
pub use display::DisplayMessage;
mod graph;
mod server;
use graph::invalid;
pub use graph::{Blueprint, Rules, Team};
use rand::seq::SliceRandom;
pub use server::{hit, Bindings};
pub use sigma_ecs::{Entity, Registry};
use sigma_yaml::Node;
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    sync::Arc,
    time::Duration,
};

/// Server-owned input/output on each participating ECS entity.
#[derive(Clone, Debug, PartialEq)]
pub struct Player
{
    pub name:       String,
    pub health:     i32,
    pub max_health: i32,
    pub position:   Option<(f32, f32)>,
}
impl Default for Player
{
    fn default() -> Self
    {
        Self {
            name:       String::new(),
            health:     100,
            max_health: 100,
            position:   None,
        }
    }
}

/// Optional one-shot component on a victim. Consumed on the next update.
#[derive(Clone, Copy, Debug)]
pub struct Damage
{
    pub attacker: Option<Entity>,
    pub amount:   i32,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct TeamStats
{
    pub score: u64,
    pub wins:  u64,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Stats
{
    pub team:            Option<String>,
    pub wins:            u64,
    pub movement_locked: bool,
    pub kills:           u64,
    pub deaths:          u64,
    pub score:           u64,
    pub items:           BTreeMap<String, u64>,
    /// Resolved label values, indexed by UI Editor Id.
    pub hud:             BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State
{
    /// Connected non-participants in admission order.
    pub spectators:   Vec<Entity>,
    /// Stable names for every connected entity, including spectators.
    pub names:        BTreeMap<Entity, String>,
    pub teams:        BTreeMap<String, TeamStats>,
    pub round:        u64,
    pub intermission: bool,
    pub phase:        String,
    pub remaining:    u64,
    pub round_time:   u64,
    pub days:         u64,
    pub winner:       String,
    /// Entities named by the last `declareWinner`, for clients that show who won.
    pub winners:      Vec<Entity>,
    /// The phase is `rules.finished`: the match is over.
    pub finished:     bool,
    pub variables:    BTreeMap<String, String>,
}

#[derive(Default)]
struct Member
{
    spawn:  Option<(f32, f32)>,
    player: Player,
    stats:  Stats,
    labels: BTreeMap<String, String>,
    zones:  BTreeMap<usize, Duration>,
}
#[derive(Default, Clone, Copy)]
struct Context
{
    actor:      Option<Entity>,
    victim:     Option<Entity>,
    // Snapshot the triggering kill even if several kills are queued or a branch waits.
    kill_count: Option<u64>,
}
struct Job
{
    node:  usize,
    ctx:   Context,
    index: usize,
    due:   Duration,
}

/// Deterministic clock for a single match. Server installation drives this automatically.
pub struct Game
{
    roster:        Vec<Entity>,
    winning_teams: Vec<String>,
    graph:         Arc<Blueprint>,
    state:         State,
    players:       BTreeMap<Entity, Member>,
    last_killer:   Option<Entity>,
    jobs:          VecDeque<Job>,
    now:           Duration,
    next_second:   Duration,
    messages:      Vec<String>,
    serial:        u64,
    departing:     Option<(Entity, Member)>,
}
impl Blueprint
{
    pub fn start(self) -> Game
    {
        Game::new(Arc::new(self))
    }
}
impl Game
{
    fn new(graph: Arc<Blueprint>) -> Self
    {
        let state = State {
            names:        BTreeMap::new(),
            spectators:   vec![],
            teams:        graph
                .rules
                .teams
                .iter()
                .map(|t| (t.name.clone(), TeamStats::default()))
                .collect(),
            round:        1,
            intermission: false,
            phase:        graph.rules.waiting.clone(),
            remaining:    0,
            round_time:   0,
            days:         1,
            winner:       String::new(),
            winners:      Vec::new(),
            finished:     false,
            variables:    graph.vars.clone(),
        };
        Game {
            winning_teams: vec![],
            graph,
            roster: vec![],
            state,
            players: BTreeMap::new(),
            last_killer: None,
            jobs: VecDeque::new(),
            now: Duration::ZERO,
            next_second: Duration::from_secs(1),
            messages: vec![],
            serial: 0,
            departing: None,
        }
    }
    pub fn state(&self) -> &State
    {
        &self.state
    }
    pub fn messages(&self) -> &[String]
    {
        &self.messages
    }
    pub fn active(&self) -> bool
    {
        let r = &self.graph.rules;
        ![&r.waiting, &r.starting, &r.finished].contains(&&self.state.phase)
    }
    fn alive(&self) -> impl Iterator<Item = Entity> + '_
    {
        self.players
            .iter()
            .filter(|(_, m)| m.player.health > 0)
            .map(|(&id, _)| id)
    }
    fn schedule(&mut self, job: Job) -> io::Result<()>
    {
        if self.jobs.len() >= 1000
        {
            return Err(invalid("too many pending Blueprint branches"));
        }
        self.jobs.push_back(job);
        Ok(())
    }
    fn emit(&mut self, event: &str, actor: Option<Entity>, victim: Option<Entity>)
        -> io::Result<()>
    {
        let graph = Arc::clone(&self.graph);
        for &node in graph.events.get(event).into_iter().flatten()
        {
            self.schedule(Job {
                node,
                ctx: Context {
                    actor,
                    victim,
                    kill_count: actor
                        .filter(|_| event == "kill")
                        .and_then(|id| self.players.get(&id))
                        .map(|p| p.stats.kills),
                },
                index: 0,
                due: self.now,
            })?;
        }
        Ok(())
    }
    fn transition(&mut self, phase: &str) -> io::Result<()>
    {
        if self.state.phase == phase
        {
            return Ok(());
        }
        let active = self.active();
        self.state.phase = phase.into();
        self.state.finished = phase == self.graph.rules.finished;
        if self.active() != active || phase == self.graph.rules.starting
        {
            self.next_second = self.now + Duration::from_secs(1);
        }
        if phase != self.graph.rules.starting
        {
            self.state.remaining = 0;
        }
        if self.state.finished
        {
            self.state.remaining = self.graph.rules.restart;
            self.next_second = self.now + Duration::from_secs(1);
            for p in self.players.values_mut()
            {
                p.stats.movement_locked = false;
            }
        }
        self.emit("state", None, None)
    }
    fn lobby(&mut self) -> io::Result<()>
    {
        if self.state.intermission
        {
            if self.state.remaining == 0
            {
                return self.next_round();
            }
            return Ok(());
        }
        let graph = Arc::clone(&self.graph);
        let r = &graph.rules;
        if self.active() || self.state.phase == r.finished
        {
            return Ok(());
        }
        if self.players.len() < r.min
        {
            return self.transition(&r.waiting);
        }
        let starting = self.state.phase == r.starting;
        if !starting
        {
            self.state.remaining = r.delay;
        }
        if self.players.len() >= r.fast_at
        {
            self.state.remaining = self.state.remaining.min(r.fast_delay);
        }
        if self.state.remaining == 0
        {
            self.place_teams();
            self.transition(&r.playing)?;
            self.emit("start", None, None)?;
            self.emit("roundStart", None, None)?;
        }
        else if !starting
        {
            self.transition(&r.starting)?;
            self.emit("countdown", None, None)?;
        }
        Ok(())
    }
    fn assign_team(&self) -> Member
    {
        let mut member = Member::default();
        if let Some(team) = self.graph.rules.teams.iter().min_by_key(|t| {
            self.players
                .values()
                .filter(|p| p.stats.team.as_ref() == Some(&t.name))
                .count()
        })
        {
            member.stats.team = Some(team.name.clone());
            member.spawn = team.spawns.iter().copied().min_by_key(|pt| {
                self.players
                    .values()
                    .filter(|p| p.stats.team == member.stats.team && p.spawn == Some(*pt))
                    .count()
            });
        }
        member
    }
    fn place_teams(&mut self)
    {
        for p in self.players.values_mut()
        {
            if p.spawn.is_some()
            {
                p.player.position = p.spawn;
            }
        }
    }
    fn select_teams(&mut self, names: Vec<String>)
    {
        self.state.winner = names.join(", ");
        self.state.winners = self
            .players
            .iter()
            .filter(|(_, p)| p.stats.team.as_ref().is_some_and(|t| names.contains(t)))
            .map(|(&id, _)| id)
            .collect();
        self.winning_teams = names;
    }
    fn end_round(&mut self) -> io::Result<()>
    {
        let graph = Arc::clone(&self.graph);
        self.jobs.clear();
        for name in &self.winning_teams
        {
            self.state.teams.get_mut(name).unwrap().wins += 1;
        }
        for id in &self.state.winners
        {
            if let Some(p) = self.players.get_mut(id)
            {
                p.stats.wins += 1;
            }
        }
        let winner = self.state.winners.first().copied();
        self.emit("roundEnd", winner, None)?;
        if self.state.round >= graph.rules.rounds
        {
            if !self.state.teams.is_empty()
            {
                let best = self.state.teams.values().map(|t| t.wins).max().unwrap_or(0);
                self.select_teams(
                    self.state
                        .teams
                        .iter()
                        .filter(|(_, t)| best > 0 && t.wins == best)
                        .map(|(name, _)| name.clone())
                        .collect(),
                );
            }
            else if graph.rules.rounds > 1
            {
                let best = self
                    .players
                    .values()
                    .map(|p| p.stats.wins)
                    .max()
                    .unwrap_or(0);
                self.state.winners = self
                    .players
                    .iter()
                    .filter(|(_, p)| best > 0 && p.stats.wins == best)
                    .map(|(&id, _)| id)
                    .collect();
                self.state.winner = self
                    .state
                    .winners
                    .iter()
                    .map(|id| self.players[id].player.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            return self.transition(&graph.rules.finished);
        }
        self.state.intermission = true;
        self.state.remaining = graph.rules.intermission;
        self.transition(&graph.rules.starting)
    }

    fn next_round(&mut self) -> io::Result<()>
    {
        let graph = Arc::clone(&self.graph);
        self.jobs.clear();
        self.state.intermission = false;
        self.state.round += 1;
        self.state.round_time = 0;
        self.winning_teams.clear();
        self.state.winners.clear();
        self.state.winner.clear();
        self.last_killer = None;
        for p in self.players.values_mut()
        {
            p.player.health = p.player.max_health;
            p.stats.movement_locked = false;
            p.zones.clear();
        }
        self.place_teams();
        self.transition(&graph.rules.playing)?;
        self.emit("roundStart", None, None)
    }

    fn teams_alive(&self) -> usize
    {
        self.alive()
            .filter_map(|id| self.players[&id].stats.team.as_ref())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }
    fn survivor(&mut self, before: usize, teams_before: usize) -> io::Result<()>
    {
        if self.active() && teams_before > 1 && self.teams_alive() == 1
        {
            let last = self.alive().next();
            self.emit("teamSurvivor", last, None)?;
        }
        if self.active() && before > 1 && self.alive().count() == 1
        {
            let last = self.alive().next();
            self.emit("survivor", last, None)?;
        }
        Ok(())
    }
    fn damage(&mut self, id: Entity, hit: Damage) -> io::Result<()>
    {
        if let Some(attacker) = hit.attacker.filter(|&a| a != id)
        {
            if let (Some(a), Some(b)) = (self.players.get(&attacker), self.players.get(&id))
            {
                if a.stats.team.is_some() && a.stats.team == b.stats.team
                {
                    return Ok(());
                }
            }
        }
        if hit
            .attacker
            .is_some_and(|id| self.state.spectators.contains(&id))
        {
            return Ok(());
        }
        if !self.active() || hit.amount <= 0
        {
            return Ok(());
        }
        let before = self.alive().count();
        let teams_before = self.teams_alive();
        let Some(m) = self.players.get_mut(&id)
        else
        {
            return Ok(());
        };
        if m.player.health <= 0
        {
            return Ok(());
        }
        m.player.health = (m.player.health - hit.amount).max(0);
        if m.player.health > 0
        {
            return Ok(());
        }
        m.zones.clear();
        m.stats.deaths += 1;
        if let Some(k) = hit.attacker.filter(|&k| k != id)
        {
            if let Some(killer) = self.players.get_mut(&k)
            {
                killer.stats.kills += 1;
                self.last_killer = Some(k);
                self.emit("kill", Some(k), Some(id))?;
            }
        }
        self.emit("death", Some(id), Some(id))?;
        self.survivor(before, teams_before)
    }
    fn value(&self, k: &str, id: Option<Entity>) -> Option<String>
    {
        let p = id.and_then(|id| {
            self.players.get(&id).or_else(|| {
                self.departing
                    .as_ref()
                    .filter(|(e, _)| *e == id)
                    .map(|(_, m)| m)
            })
        });
        let s = &self.state;
        let team = p.and_then(|m| m.stats.team.as_ref());
        let totals = team.and_then(|t| s.teams.get(t));
        Some(match k
        {
            "team" => team.cloned().unwrap_or_default(),
            "teamScore" => totals.map_or(0, |t| t.score).to_string(),
            "teamWins" => totals.map_or(0, |t| t.wins).to_string(),
            "teamsAlive" => self.teams_alive().to_string(),
            "player" => p.map(|m| m.player.name.clone()).unwrap_or_default(),
            "kills" => p.map_or(0, |m| m.stats.kills).to_string(),
            "score" => p.map_or(0, |m| m.stats.score).to_string(),
            "deaths" => p.map_or(0, |m| m.stats.deaths).to_string(),
            "players" => self.players.len().to_string(),
            "playersAlive" => self.alive().count().to_string(),
            "state" => s.phase.clone(),
            "winner" => s.winner.clone(),
            "days" => s.days.to_string(),
            "roundTime" => s.round_time.to_string(),
            "remaining" => s.remaining.to_string(),
            "round" => s.round.to_string(),
            "rounds" => self.graph.rules.rounds.to_string(),
            "wins" => p.map_or(0, |m| m.stats.wins).to_string(),
            _ => s.variables.get(k)?.clone(),
        })
    }
    fn format(&self, src: &str, id: Option<Entity>) -> String
    {
        let mut out = String::new();
        let mut rest = src;
        while let Some((head, tail)) = rest.split_once('{')
        {
            let Some((key, next)) = tail.split_once('}')
            else
            {
                break;
            };
            out.push_str(head);
            if let Some(v) = self.value(key, id)
            {
                out.push_str(&v)
            }
            else
            {
                out.push('{');
                out.push_str(key);
                out.push('}')
            }
            rest = next;
        }
        out.push_str(rest);
        out
    }
    fn condition(&self, c: &Node, ctx: Context) -> bool
    {
        let id = ctx.actor;
        let metric = c["metric"].raw();
        let key = if metric == "variable"
        {
            c["variable"].raw()
        }
        else
        {
            metric
        };
        let val = self.value(key, id).unwrap_or_default();
        let primary = if metric == "killsEvery"
        {
            let count = ctx
                .kill_count
                .or_else(|| {
                    id.and_then(|id| self.players.get(&id))
                        .map(|p| p.stats.kills)
                })
                .unwrap_or(0);
            count > 0 && count.is_multiple_of(c["every"].as_int() as u64)
        }
        else if metric == "state"
        {
            val == c["state"].raw()
        }
        else if c["min"].is_null() && c["max"].is_null()
        {
            true
        }
        else
        {
            val.parse::<f64>().is_ok_and(|v| {
                v >= c["min"].as_double_or(f64::NEG_INFINITY)
                    && v <= c["max"].as_double_or(f64::INFINITY)
            })
        };
        let mut tests = c["tests"].items().iter().map(|t| {
            let a = self.value(t["key"].raw(), id).unwrap_or_default();
            let b = self.format(t["value"].raw(), id);
            let op = t["op"].raw();
            if op == "="
            {
                return a == b;
            }
            if op == "≠"
            {
                return a != b;
            }
            let (Ok(x), Ok(y)) = (a.parse::<f64>(), b.parse::<f64>())
            else
            {
                return false;
            };
            match op
            {
                "≥" => x >= y,
                "≤" => x <= y,
                ">" => x > y,
                "<" => x < y,
                _ => false,
            }
        });
        if c["mode"].raw() == "any"
        {
            primary || tests.any(|v| v)
        }
        else
        {
            primary && tests.all(|v| v)
        }
    }
    fn targets(&self, a: &Node, ctx: Context) -> Vec<Entity>
    {
        let single = match a["target"].raw()
        {
            "actor" => ctx.actor,
            "victim" => ctx.victim,
            "lastKiller" => self.last_killer,
            "leader" => self
                .players
                .iter()
                .rev()
                .max_by_key(|(_, p)| p.stats.score)
                .map(|(&id, _)| id),
            "alive" => return self.alive().collect(),
            "dead" =>
            {
                return self
                    .players
                    .iter()
                    .filter(|(_, m)| m.player.health == 0)
                    .map(|(&id, _)| id)
                    .collect()
            }
            "all" => return self.players.keys().copied().collect(),
            "random" =>
            {
                let mut ids: Vec<_> = self.players.keys().copied().collect();
                ids.shuffle(&mut rand::thread_rng());
                ids.truncate(match a["type"].raw()
                {
                    "killPlayer" | "eliminatePlayer" | "revivePlayer" =>
                    {
                        a["amount"].as_int() as usize
                    }
                    _ => 1,
                });
                return ids;
            }
            _ => None,
        };
        single
            .filter(|k| self.players.contains_key(k))
            .into_iter()
            .collect()
    }
    fn action(&mut self, a: &Node, ctx: Context) -> io::Result<()>
    {
        let kind = a["type"].raw();
        let amount = a["amount"].as_int() as u64;
        match kind
        {
            "broadcastMessage" => self
                .messages
                .push(self.format(a["message"].raw(), ctx.actor)),
            "setVariable" | "addVariable" =>
            {
                let key = a["variable"].raw();
                let val = self
                    .state
                    .variables
                    .get_mut(key)
                    .expect("validated variable");
                if kind == "setVariable"
                {
                    *val = a["value"].as_string();
                }
                else
                {
                    let sum = val
                        .parse::<f64>()
                        .map_err(|_| invalid(format!("non-numeric variable {key}")))?
                        + a["value"].as_double();
                    if !sum.is_finite()
                    {
                        return Err(invalid("variable overflow"));
                    }
                    *val = sum.to_string();
                }
            }
            "advanceDay" => self.state.days += amount,
            "setGameState" => self.transition(a["state"].raw())?,
            "declareWinner" =>
            {
                let targets = self.targets(a, ctx);
                if !self.state.teams.is_empty()
                {
                    let names = if a["target"].raw() == "leader"
                    {
                        let best = self
                            .state
                            .teams
                            .values()
                            .map(|t| t.score)
                            .max()
                            .unwrap_or(0);
                        self.state
                            .teams
                            .iter()
                            .filter(|(_, t)| t.score == best)
                            .map(|(name, _)| name.clone())
                            .collect()
                    }
                    else
                    {
                        targets
                            .iter()
                            .filter_map(|id| self.players[id].stats.team.clone())
                            .collect::<std::collections::BTreeSet<_>>()
                            .into_iter()
                            .collect()
                    };
                    self.select_teams(names);
                    return Ok(());
                }
                self.state.winners = targets;
                self.state.winner = self
                    .state
                    .winners
                    .iter()
                    .map(|id| self.players[id].player.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            _ =>
            {
                for id in self.targets(a, ctx)
                {
                    let p = self.players.get_mut(&id).unwrap();
                    match kind
                    {
                        "killPlayer" | "eliminatePlayer" | "damagePlayer" => self.damage(
                            id,
                            Damage {
                                attacker: ctx.actor,
                                amount:   if kind == "damagePlayer"
                                {
                                    amount as i32
                                }
                                else
                                {
                                    i32::MAX
                                },
                            },
                        )?,
                        "revivePlayer" =>
                        {
                            if p.player.health == 0 && p.spawn.is_some()
                            {
                                p.player.position = p.spawn;
                            }
                            p.player.health = p.player.max_health;
                        }
                        "healPlayer" =>
                        {
                            if p.player.health > 0
                            {
                                p.player.health = p
                                    .player
                                    .health
                                    .saturating_add(amount as i32)
                                    .min(p.player.max_health)
                            }
                        }
                        "lockMovement" | "unlockMovement" =>
                        {
                            p.stats.movement_locked = kind == "lockMovement"
                        }
                        "teleport" =>
                        {
                            use rand::Rng;
                            let mut rng = rand::thread_rng();
                            let pts = a["points"].items();
                            let point = if a["mode"].raw() == "fixed"
                            {
                                &pts[0]
                            }
                            else
                            {
                                pts.choose(&mut rng).unwrap()
                            };
                            let (mut x, mut y) = (point["x"].as_float(), point["y"].as_float());
                            if a["mode"].raw() == "radius"
                            {
                                let radius = rng.gen::<f32>().sqrt() * a["radius"].as_float();
                                let angle = rng.gen::<f32>() * std::f32::consts::TAU;
                                x += radius * angle.cos();
                                y += radius * angle.sin();
                            }
                            p.player.position = Some((x, y));
                            p.zones.clear();
                        }
                        "addScore" =>
                        {
                            p.stats.score += amount;
                            if let Some(name) = &p.stats.team
                            {
                                self.state.teams.get_mut(name).unwrap().score += amount;
                            }
                        }
                        "giveItem" | "removeItem" =>
                        {
                            let v = p.stats.items.entry(a["item"].as_string()).or_default();
                            *v = if kind == "giveItem"
                            {
                                *v + amount
                            }
                            else
                            {
                                v.saturating_sub(amount)
                            };
                        }
                        "showText" =>
                        {
                            let key = a["element"].raw();
                            let msg = a["message"].raw();
                            p.labels.insert(
                                key.into(),
                                if msg.is_empty()
                                {
                                    self.graph.labels[key].clone()
                                }
                                else
                                {
                                    msg.into()
                                },
                            );
                        }
                        "hideText" =>
                        {
                            p.labels.remove(a["element"].raw());
                        }
                        _ => unreachable!("validated action"),
                    }
                }
            }
        }
        Ok(())
    }
    fn run(&mut self) -> io::Result<()>
    {
        let graph = Arc::clone(&self.graph);
        let mut budget = 500;
        'jobs: while let Some(i) = self.jobs.iter().position(|j| j.due <= self.now)
        {
            if budget == 0
            {
                return Err(invalid("Blueprint loop: more than 500 steps"));
            }
            budget -= 1;
            let job = self.jobs.remove(i).unwrap();
            let n = &graph.nodes[job.node];
            let mut branch = None;
            match n["type"].raw()
            {
                "end" =>
                {
                    if !self.state.intermission && !self.state.finished
                    {
                        self.end_round()?;
                    }
                    continue;
                }
                "condition" => branch = Some(self.condition(&n["condition"], job.ctx)),
                "action" =>
                {
                    for (j, a) in n["actions"].items().iter().enumerate().skip(job.index)
                    {
                        if a["type"].raw() == "wait"
                        {
                            self.schedule(Job {
                                index: j + 1,
                                due: self.now + Duration::from_secs(a["amount"].as_int() as u64),
                                ..job
                            })?;
                            continue 'jobs;
                        }
                        self.action(a, job.ctx)?;
                    }
                }
                _ => (),
            }
            for &(label, node) in &graph.edges[job.node]
            {
                if label == branch
                {
                    self.schedule(Job {
                        node,
                        ctx: job.ctx,
                        due: self.now,
                        index: 0,
                    })?;
                }
            }
        }
        Ok(())
    }
    // Take the whole connection batch before evaluating fastDelay, including zero.
    fn admit(&mut self, reg: &mut Registry, reset: bool) -> io::Result<()>
    {
        if self.active() || self.state.intermission || self.state.finished
        {
            return Ok(());
        }
        let slots = self.graph.rules.max.saturating_sub(self.players.len());
        let count = slots.min(self.state.spectators.len());
        let joining: Vec<_> = self.state.spectators.drain(..count).collect();
        for &id in &joining
        {
            let mut member = self.assign_team();
            let mut input = reg.get_untracked::<Player>(id).clone();
            input.max_health = input.max_health.max(1);
            input.health = if reset
            {
                input.max_health
            }
            else
            {
                input.health.clamp(0, input.max_health)
            };
            input.name = self.state.names[&id].clone();
            input.position = member.spawn.or(input.position);
            member.player = input;
            self.players.insert(id, member);
            self.roster.push(id);
        }
        for id in joining
        {
            self.emit("join", Some(id), None)?;
            self.run()?;
        }
        Ok(())
    }

    fn restart(&mut self, reg: &mut Registry) -> io::Result<()>
    {
        // Waiting spectators go first, then rotate the previous roster in admission order.
        let mut next = Self::new(Arc::clone(&self.graph));
        next.serial = self.serial;
        next.state.names = std::mem::take(&mut self.state.names);
        next.state.spectators = std::mem::take(&mut self.state.spectators);
        next.state.spectators.append(&mut self.roster);
        for &id in &next.state.spectators
        {
            reg.remove::<Stats>(id);
            reg.remove::<Damage>(id);
            let player = reg.get::<Player>(id);
            player.health = player.max_health.max(1);
        }
        *self = next;
        // Publish waiting for one poll, even when the new lobby is already full.
        self.admit(reg, true)
    }

    fn sync(&mut self, reg: &mut Registry) -> io::Result<()>
    {
        let mut ids = reg.entities_with::<Player>();
        ids.sort_unstable();
        self.state
            .names
            .retain(|id, _| ids.binary_search(id).is_ok());
        self.state
            .spectators
            .retain(|id| ids.binary_search(id).is_ok());
        self.roster.retain(|id| ids.binary_search(id).is_ok());
        for &id in &ids
        {
            let name = &mut reg.get_untracked_mut::<Player>(id).name;
            if !self.state.names.contains_key(&id)
            {
                self.serial += 1;
                self.state.spectators.push(id);
                self.state.names.insert(
                    id,
                    if name.is_empty()
                    {
                        format!("J{}", self.serial)
                    }
                    else
                    {
                        name.clone()
                    },
                );
            }
            if name.is_empty()
            {
                name.clone_from(&self.state.names[&id]);
            }
            else if name != &self.state.names[&id]
            {
                self.state.names.insert(id, name.clone());
            }
        }
        let gone: Vec<_> = self
            .players
            .keys()
            .filter(|id| ids.binary_search(id).is_err())
            .copied()
            .collect();
        // Import all ECS values before a join or leave branch can modify another player.
        let mut hits = Vec::new();
        for &id in &ids
        {
            let mut hit = reg.remove::<Damage>(id);
            if let Some(p) = self.players.get_mut(&id)
            {
                let mut input = reg.get_untracked::<Player>(id).clone();
                input.max_health = input.max_health.max(1);
                input.health = input.health.clamp(0, input.max_health);
                if input.health == 0 && p.player.health > 0
                {
                    hit = Some(Damage {
                        attacker: hit.and_then(|h| h.attacker),
                        amount:   i32::MAX,
                    });
                    input.health = p.player.health;
                }
                else if p.player.health == 0
                {
                    input.health = 0;
                }
                if p.stats.movement_locked
                {
                    input.position = p.player.position;
                }
                p.player = input;
            }
            if let Some(damage) = hit
            {
                hits.push((id, damage));
            }
        }
        for id in gone
        {
            let before = self.alive().count();
            let teams_before = self.teams_alive();
            self.departing = self.players.remove(&id).map(|m| (id, m));
            reg.remove::<Stats>(id);
            if self.state.phase == self.graph.rules.finished
            {
                self.departing = None;
                continue;
            }
            self.emit("leave", Some(id), None)?;
            self.survivor(before, teams_before)?;
            self.run()?;
            self.departing = None;
        }
        self.admit(reg, false)?;
        for &id in &self.state.spectators
        {
            reg.remove::<Stats>(id);
        }
        self.lobby()?;
        self.run()?;
        for (id, hit) in hits
        {
            self.damage(id, hit)?;
            self.run()?;
        }
        Ok(())
    }

    /// Detect zone exits even between two one-second ticks. Each entry fires once.
    fn zones(&mut self, until: &mut Duration) -> io::Result<()>
    {
        let graph = Arc::clone(&self.graph);
        let mut ready = Vec::new();
        for z in &graph.zones
        {
            for (&id, p) in &mut self.players
            {
                let inside = p.player.health > 0
                    && p.player
                        .position
                        .is_some_and(|(x, y)| (x as f64 - z.x).hypot(y as f64 - z.y) <= z.radius);
                if !inside
                {
                    p.zones.remove(&z.index);
                    continue;
                }
                let due = p
                    .zones
                    .entry(z.index)
                    .or_insert_with(|| self.now + Duration::from_secs(z.seconds));
                if *due <= self.now
                {
                    *due = Duration::MAX;
                    ready.push((z.index, id));
                }
                *until = (*until).min(*due);
            }
        }
        for (node, id) in ready
        {
            self.schedule(Job {
                node,
                ctx: Context {
                    actor: Some(id),
                    ..Context::default()
                },
                due: self.now,
                index: 0,
            })?;
        }
        Ok(())
    }

    /// Read authoritative ECS inputs, advance the clock, then publish only changed components.
    /// The caller supplies elapsed simulation time, never an absolute timestamp.
    pub fn update(&mut self, reg: &mut Registry, elapsed: Duration) -> io::Result<()>
    {
        let end = self
            .now
            .checked_add(elapsed)
            .filter(|&t| t < Duration::from_secs(u64::MAX - 10000))
            .ok_or_else(|| invalid("clock overflow"))?;
        self.messages.clear();
        self.sync(reg)?;
        if self.state.phase == self.graph.rules.waiting && self.jobs.is_empty()
        {
            self.now = end;
            self.next_second = end + Duration::from_secs(1);
        }
        loop
        {
            if self.state.finished
            {
                if end >= self.next_second
                {
                    let ticks = 1 + (end - self.next_second).as_secs();
                    if ticks >= self.state.remaining
                    {
                        self.restart(reg)?;
                        break;
                    }
                    self.state.remaining -= ticks;
                    self.next_second += Duration::from_secs(ticks);
                }
                self.now = end;
                break;
            }
            if self.now >= self.next_second
            {
                self.next_second += Duration::from_secs(1);
                if self.active()
                {
                    self.state.round_time += 1;
                    self.emit("tick", None, None)?;
                    let limit = self.graph.rules.duration;
                    if limit > 0 && self.state.round_time >= limit
                    {
                        self.run()?;
                        if self.active()
                        {
                            self.end_round()?;
                        }
                    }
                }
                else if self.state.phase == self.graph.rules.starting
                {
                    self.state.remaining = self.state.remaining.saturating_sub(1);
                    self.lobby()?;
                }
            }
            let mut next = end.min(self.next_second);
            if self.active()
            {
                self.zones(&mut next)?;
            }
            self.run()?;
            if self.now == end
            {
                break;
            }
            for job in &self.jobs
            {
                next = next.min(job.due);
            }
            self.now = next;
        }
        for (&id, m) in &self.players
        {
            if *reg.get_untracked::<Player>(id) != m.player
            {
                *reg.get::<Player>(id) = m.player.clone();
            }
            let mut stats = m.stats.clone();
            for (key, src) in &m.labels
            {
                stats.hud.insert(key.clone(), self.format(src, Some(id)));
            }
            if reg.try_get_untracked::<Stats>(id).as_deref() != Some(&stats)
            {
                reg.add(id, stats);
            }
        }
        Ok(())
    }
}
