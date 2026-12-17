//! Copies the Blueprint match state (server side) into each player's [`MatchResult`].
use sigma_blueprint::State;
use sigma_ecs::Registry;

use crate::components::{MatchResult, Player};
use crate::core::system::System;

#[derive(Default)]
pub struct MatchResultSystem;

impl System for MatchResultSystem
{
    fn update(&mut self, r: &mut Registry, _dt: f32)
    {
        // No Blueprint rules (solo, or a server without rules file): nothing to report.
        let Some(id) = r.entities_with::<State>().first().copied()
        else
        { return; };
        let (finished, winner, winners) = {
            let s = r.get_untracked::<State>(id);
            (s.finished, s.winner.clone(), s.winners.clone())
        };
        for e in r.entities_with::<Player>()
        {
            let result = MatchResult
            {
                finished,
                won: winners.contains(&e),
                winner: winner.clone(),
            };
            // Only a real change is replicated.
            if r.try_get_untracked::<MatchResult>(e).as_deref() != Some(&result)
            { r.add(e, result); }
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn each_player_learns_the_end_and_whether_it_won()
    {
        let mut r = Registry::new();
        let (a, b) = (r.create(), r.create());
        r.add(a, Player::default());
        r.add(b, Player::default());
        let mut system = MatchResultSystem;
        system.update(&mut r, 0.0);
        assert!(!r.has::<MatchResult>(a), "no Blueprint state, no result");

        let state = r.create();
        r.add(
            state,
            State
            {
                round: 1,
                intermission: false,
                phase:      "finished".into(),
                remaining:  0,
                round_time: 0,
                days:       1,
                winner:     "J1".into(),
                winners:    vec![a],
                finished:   true,
                variables:  Default::default(),
            },
        );
        system.update(&mut r, 0.0);
        let (ra, rb) = (r.get_untracked::<MatchResult>(a).clone(), r.get_untracked::<MatchResult>(b).clone());
        assert!(ra.finished && ra.won && ra.winner == "J1");
        assert!(rb.finished && !rb.won);
    }
}
