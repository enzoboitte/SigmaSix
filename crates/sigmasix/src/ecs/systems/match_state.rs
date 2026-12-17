//! Server side: turns the Blueprint match state into what clients show (waiting room,
//! result) and makes late joiners spectators ("ghosts").
use sigma_blueprint::State;
use sigma_ecs::{Entity, Registry};

use crate::components::{stage, Collider, MatchInfo, MatchPlayer, NetOwner, Player};
use crate::core::system::System;

/// Phase names and player minimum of the rules file, read by the server at start.
pub struct MatchRules
{
    pub waiting:  String,
    pub starting: String,
    pub min:      u32,
}

#[derive(Default)]
pub struct MatchSystem
{
    /// Entity carrying the replicated [`MatchInfo`].
    info: Option<Entity>,
}

/// Stage and countdown of the Blueprint state. A countdown between two rounds
/// (`intermission`) is still play: players stay on the map.
fn stage_of(s: &State, rules: &MatchRules) -> (u8, u32)
{
    if s.finished
    { (stage::FINISHED, 0) }
    else if !s.intermission && s.phase == rules.starting
    { (stage::LOBBY, s.remaining.min(u32::MAX as u64) as u32) }
    else if !s.intermission && s.phase == rules.waiting
    { (stage::LOBBY, 0) }
    else
    { (stage::PLAYING, 0) }
}

/// Blueprint decides who plays: its spectators, and everybody once the match is over.
fn is_ghost(s: &State, e: Entity) -> bool
{ s.finished || s.spectators.contains(&e) }

impl System for MatchSystem
{
    fn update(&mut self, r: &mut Registry, _dt: f32)
    {
        // Only a server started with a rules file has both.
        let Some(rules) = r.entities_with::<MatchRules>().first().copied()
        else
        { return; };
        let Some(state) = r.entities_with::<State>().first().copied()
        else
        { return; };
        let (stage, countdown, s) = {
            let rules = r.get_untracked::<MatchRules>(rules);
            let s     = r.get_untracked::<State>(state);
            let (stage, countdown) = stage_of(&s, &rules);
            (stage, countdown, s.clone())
        };
        let min_players = r.get_untracked::<MatchRules>(rules).min;

        let mut players: Vec<(u32, Entity)> = r
            .entities_with::<Player>()
            .into_iter()
            .filter_map(|e| r.try_get_untracked::<NetOwner>(e).map(|o| (o.peer, e)))
            .collect();
        players.sort_unstable();

        let info = MatchInfo
        {
            stage,
            countdown,
            min_players,
            players: players
                .iter()
                .map(|(peer, e)| s.names.get(e).cloned().unwrap_or_else(|| format!("J{peer}")))
                .collect(),
            winner: s.winner.clone(),
        };
        let id = *self.info.get_or_insert_with(|| r.create());
        if r.try_get_untracked::<MatchInfo>(id).as_deref() != Some(&info)
        { r.add(id, info); }

        for (_, e) in players
        {
            let before = r.try_get_untracked::<MatchPlayer>(e).map(|m| *m);
            let now    = MatchPlayer
            {
                ghost: is_ghost(&s, e),
                won:   s.winners.contains(&e),
                spectator: s.spectators.contains(&e),
            };
            if before == Some(now)
            { continue; }
            r.add(e, now);
            // A ghost's collider is a sensor: it walks through walls and nobody bumps into it.
            if r.try_get_untracked::<Collider>(e).is_some_and(|c| c.is_trigger != now.ghost)
            { r.get::<Collider>(e).is_trigger = now.ghost; }
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn state(phase: &str, finished: bool, intermission: bool) -> State
    {
        State
        {
            spectators: Vec::new(),
            names: Default::default(),
            teams: Default::default(),
            round: 1,
            intermission,
            phase: phase.into(),
            remaining: 3,
            round_time: 0,
            days: 1,
            winner: String::new(),
            winners: Vec::new(),
            finished,
            variables: Default::default(),
        }
    }

    #[test]
    fn stages_follow_the_blueprint_phases()
    {
        let rules = MatchRules { waiting: "waiting".into(), starting: "starting".into(), min: 2 };
        assert_eq!(stage_of(&state("waiting", false, false), &rules), (stage::LOBBY, 0));
        assert_eq!(stage_of(&state("starting", false, false), &rules), (stage::LOBBY, 3));
        assert_eq!(stage_of(&state("starting", false, true), &rules).0, stage::PLAYING);
        assert_eq!(stage_of(&state("playing", false, false), &rules).0, stage::PLAYING);
        assert_eq!(stage_of(&state("finished", true, false), &rules).0, stage::FINISHED);
    }

    #[test]
    fn server_publishes_the_match_and_ghosts_late_joiners()
    {
        let mut r = Registry::new();
        let rules = r.create();
        r.add(rules, MatchRules { waiting: "waiting".into(), starting: "starting".into(), min: 2 });
        let s = r.create();
        let player = r.create();
        r.add(player, Player::default());
        r.add(player, NetOwner { peer: 1 });
        r.add(player, Collider::default());
        let late = r.create();
        let mut st = state("playing", false, false);
        st.spectators.push(late);
        st.names.insert(late, "Lou".into());
        r.add(s, st);
        r.add(late, Player::default());
        r.add(late, NetOwner { peer: 3 });
        r.add(late, Collider::default());

        MatchSystem::default().update(&mut r, 0.0);
        assert!(r.get_untracked::<MatchPlayer>(late).ghost);
        assert!(r.get_untracked::<MatchPlayer>(late).spectator);
        assert!(r.get_untracked::<Collider>(late).is_trigger);
        assert!(!r.get_untracked::<MatchPlayer>(player).ghost, "a participant plays");
        assert!(!r.get_untracked::<Collider>(player).is_trigger);
        let info = r.entities_with::<MatchInfo>()[0];
        let info = r.get_untracked::<MatchInfo>(info);
        assert_eq!((info.stage, info.min_players), (stage::PLAYING, 2));
        assert_eq!(info.players, ["J1", "Lou"]);
    }
}
