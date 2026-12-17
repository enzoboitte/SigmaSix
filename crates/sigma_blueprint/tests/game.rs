use sigma_blueprint::{Blueprint, Damage, Game, Player, Stats};
use sigma_ecs::{Entity, Registry};
use std::time::Duration;

const BATTLE: &str = include_str!("fixtures/battle.yml");
const CAPTURE: &str = include_str!("fixtures/capture.yml");
fn add(r: &mut Registry) -> Entity
{
    let id = r.create();
    r.add(id, Player::default());
    id
}
fn game(src: &str, n: usize) -> (Game, Registry, Vec<Entity>)
{
    let mut r = Registry::new();
    let ids = (0..n).map(|_| add(&mut r)).collect();
    let mut g = Blueprint::parse(src).unwrap().start();
    g.update(&mut r, Duration::ZERO).unwrap();
    (g, r, ids)
}
fn step(g: &mut Game, r: &mut Registry, ms: u64)
{
    g.update(r, Duration::from_millis(ms)).unwrap();
}

#[test]
fn countdown_and_capacity()
{
    let (mut g, mut r, ids) = game(BATTLE, 2);
    step(&mut g, &mut r, 7100);
    assert_eq!(g.state().remaining, 23);
    r.destroy(ids[0]);
    step(&mut g, &mut r, 1);
    assert_eq!(g.state().phase, "waiting");
    for _ in 0..6
    {
        add(&mut r);
    }
    step(&mut g, &mut r, 4999);
    assert_eq!(g.state().remaining, 1);
    step(&mut g, &mut r, 1);
    assert!(g.active());
    assert_eq!(g.messages(), ["En jeu · 7 joueurs"]);
    let late = [add(&mut r), add(&mut r)];
    step(&mut g, &mut r, 0);
    assert_eq!(g.state().spectators, late);
    assert_eq!(r.entities_with::<Stats>().len(), 7);
}
#[test]
fn battle_royale()
{
    let (mut g, mut r, ids) = game(BATTLE, 4);
    step(&mut g, &mut r, 30000);
    for &id in &ids[1..]
    {
        r.add(
            id,
            Damage {
                attacker: Some(ids[0]),
                amount:   100,
            },
        );
        step(&mut g, &mut r, 20);
    }
    assert_eq!(g.state().phase, "finished");
    assert!(g.state().finished);
    assert_eq!(g.state().winner, "J1");
    assert_eq!(g.state().winners, [ids[0]]);
    assert_eq!(g.state().variables["bonus"], "1");
    let stats = r.get_untracked::<Stats>(ids[0]);
    assert_eq!((stats.kills, stats.score), (3, 10));
    assert_eq!(r.get_untracked::<Stats>(ids[1]).deaths, 1);
    assert!(g
        .messages()
        .contains(&"J1 remporte la partie !".to_string()));
}
#[test]
fn continuous_capture()
{
    let (mut g, mut r, ids) = game(CAPTURE, 2);
    step(&mut g, &mut r, 30000);
    let id = ids[1];
    let inside = Some((450., 300.));
    r.get::<Player>(id).position = inside;
    step(&mut g, &mut r, 4999);
    r.get::<Player>(id).position = Some((450.5, 300.));
    step(&mut g, &mut r, 1);
    for count in 0..3
    {
        r.get::<Player>(id).position = inside;
        step(&mut g, &mut r, 4999);
        assert_eq!(r.get_untracked::<Stats>(id).score, count * 10);
        step(&mut g, &mut r, 6000);
        assert_eq!(r.get_untracked::<Stats>(id).score, (count + 1) * 10);
        r.get::<Player>(id).position = None;
        step(&mut g, &mut r, 1);
    }
    assert_eq!(g.state().winner, "J2");
}
#[test]
fn disconnected_survivor()
{
    let (mut g, mut r, ids) = game(BATTLE, 2);
    step(&mut g, &mut r, 30000);
    r.destroy(ids[0]);
    step(&mut g, &mut r, 1);
    assert_eq!(g.state().winner, "J2");
}

#[test]
fn rejects_broken_files()
{
    for broken in [
        BATTLE.replace("to: win", "to: missing"),
        BATTLE.replace("fastAt: 7", "fastAt: 9"),
        BATTLE.replace("type: addVariable", "type: typo"),
        BATTLE.replace("variable: bonus", "variable: missing"),
        CAPTURE.replace("radius: 50", "radius: 0"),
        BATTLE.replace("label: \"true\"", "label: maybe"),
    ]
    {
        assert!(Blueprint::parse(&broken).is_err());
    }
}

#[test]
fn compound_conditions_hud_and_wait()
{
    let src = BATTLE
        .replace(
            "metric: killsEvery\n      every: 3\n      min: ~\n      max: ~",
            r#"metric: kills
      min: 1
      max: ~
      mode: all
      tests:
        - key: state
          op: "="
          value: playing
        - key: players
          op: ≥
          value: "{playersAlive}""#,
        )
        .replace(
            "      - type: addScore",
            r#"      - type: showText
        element: points
        message: ""
        target: all
      - type: wait
        amount: 2
      - type: giveItem
        item: flag
        amount: 2
        target: actor
      - type: addScore"#,
        )
        + r#"
ui:
  file: hud.yml
  labels:
    - id: points
      text: "{player} {score} {bonus} {roundTime}"
"#;
    let (mut g, mut r, ids) = game(&src, 3);
    step(&mut g, &mut r, 30000);
    r.add(
        ids[2],
        Damage {
            attacker: Some(ids[1]),
            amount:   100,
        },
    );
    step(&mut g, &mut r, 1999);
    assert_eq!(r.get_untracked::<Stats>(ids[1]).hud["points"], "J2 0 0 1");
    step(&mut g, &mut r, 1);
    assert_eq!(r.get_untracked::<Stats>(ids[1]).hud["points"], "J2 10 1 2");
    assert_eq!(r.get_untracked::<Stats>(ids[0]).hud["points"], "J1 0 1 2");
    assert_eq!(r.get_untracked::<Stats>(ids[1]).items["flag"], 2);
}

#[test]
fn branch_budget_and_unknown_references()
{
    let cycle = BATTLE.to_owned()
        + r#"  - from: welcome
    to: reward
  - from: reward
    to: welcome
"#;
    let (mut g, mut r, _) = game(&cycle, 2);
    assert!(g
        .update(&mut r, Duration::from_secs(30))
        .unwrap_err()
        .to_string()
        .contains("loop"));
    let invalid = BATTLE
        .replace("element: points", "element: nowhere")
        .replace("type: addScore", "type: showText");
    assert!(Blueprint::parse(&invalid).is_err());
}

#[test]
fn canceled_countdown_and_leave_context()
{
    let src = BATTLE
        .replace("event: survivor", "event: leave")
        .replace(
            "type: declareWinner\n        target: actor",
            "type: setGameState\n        state: overtime",
        )
        .replace(
            "{winner} remporte la partie !",
            "{player} leaves · {players} · {state}",
        )
        .replace("  - from: win\n    to: end\n    label: ~\n", "");
    let (mut g, mut r, ids) = game(&src, 2);
    r.destroy(ids[0]);
    step(&mut g, &mut r, 100);
    assert_eq!(g.messages(), ["J1 leaves · 1 · overtime"]);
    assert_eq!(g.state().phase, "overtime");
}

#[test]
fn kill_milestones_are_per_player_and_survive_wait()
{
    let source=BATTLE.replace("max: 8","max: 12")
        .replace("  - from: kill\n    to: streak","  - from: kill\n    to: delay\n  - from: delay\n    to: streak")
        .replace("edges:", "  - id: delay\n    type: action\n    actions:\n      - type: wait\n        amount: 1\nedges:");
    assert!(Blueprint::parse(&source.replace("every: 3", "every: 0")).is_err());
    let (mut g, mut r, ids) = game(&source, 12);
    step(&mut g, &mut r, 5000);
    for (i, &id) in ids[2..].iter().enumerate()
    {
        r.add(
            id,
            Damage {
                attacker: Some(ids[usize::from(i >= 7)]),
                amount:   100,
            },
        );
    }
    step(&mut g, &mut r, 999);
    assert_eq!(r.get_untracked::<Stats>(ids[0]).score, 0);
    step(&mut g, &mut r, 1);
    assert_eq!(r.get_untracked::<Stats>(ids[0]).score, 20);
    assert_eq!(r.get_untracked::<Stats>(ids[1]).score, 10);
    assert_eq!(g.state().variables["bonus"], "3");
}

#[test]
fn arena_rounds_and_placement()
{
    let src = include_str!("fixtures/arena.yml");
    let (mut g, mut r, ids) = game(src, 2);
    let [a, b] = ids[..]
    else
    {
        unreachable!()
    };
    for round in 1..=3
    {
        assert_eq!(g.state().round, round);
        assert!(g.active());
        assert_eq!(r.get_untracked::<Player>(b).health, 100);
        assert!(r.get_untracked::<Stats>(a).movement_locked);
        let pos = r.get_untracked::<Player>(a).position.unwrap();
        assert!([(100., 150.), (500., 300.)]
            .iter()
            .any(|&(x, y)| (pos.0 - x).hypot(pos.1 - y) <= 40.001));
        r.get::<Player>(a).position = Some((999., 999.));
        step(&mut g, &mut r, 2000);
        assert_eq!(r.get_untracked::<Player>(a).position, Some(pos));
        assert!(!r.get_untracked::<Stats>(a).movement_locked);
        let (attacker, victim) = if round == 3 { (b, a) } else { (a, b) };
        r.add(
            victim,
            Damage {
                attacker: Some(attacker),
                amount:   100,
            },
        );
        step(&mut g, &mut r, 0);
        if round < 3
        {
            assert!(g.state().intermission);
            step(&mut g, &mut r, 2000);
        }
    }
    assert!(g.state().finished);
    assert_eq!(g.state().winners, [a]);
    assert_eq!(r.get_untracked::<Stats>(a).wins, 2);
    let (_, r, ids) = game(&src.replace("mode: radius", "mode: random"), 2);
    for id in ids
    {
        assert!(
            [(100., 150.), (500., 300.)].contains(&r.get_untracked::<Player>(id).position.unwrap())
        );
    }
    let (mut g, mut r, ids) = game(
        &src.replace("mode: radius", "mode: fixed")
            .replace("duration: 0", "duration: 3"),
        2,
    );
    assert_eq!(
        r.get_untracked::<Player>(ids[0]).position,
        Some((100., 150.))
    );
    step(&mut g, &mut r, 3000);
    assert!(g.state().intermission);
}

const TEAMS: &str = include_str!("../../../tools/blueprint/src/examples/teams.yml");

#[test]
fn team_rounds_friendly_fire_and_score()
{
    let (mut g, mut r, ids) = game(TEAMS, 4);
    let [a, b, c, d] = ids[..]
    else
    {
        unreachable!()
    };
    assert_eq!(g.state().teams.len(), 2);
    for (id, name, pos) in [
        (a, "Rouge", (100., 150.)),
        (b, "Bleu", (500., 300.)),
        (c, "Rouge", (100., 230.)),
        (d, "Bleu", (500., 220.)),
    ]
    {
        assert_eq!(r.get_untracked::<Stats>(id).team.as_deref(), Some(name));
        assert_eq!(r.get_untracked::<Player>(id).position, Some(pos));
    }
    for round in 1..=3
    {
        step(&mut g, &mut r, 2000);
        assert_eq!(g.state().round, round);
        assert_eq!(r.get_untracked::<Player>(a).position, Some((100., 150.)));
        r.add(
            c,
            Damage {
                attacker: Some(a),
                amount:   100,
            },
        );
        step(&mut g, &mut r, 0);
        assert_eq!(r.get_untracked::<Player>(c).health, 100);
        sigma_blueprint::hit(&mut r, c, a, 100);
        sigma_blueprint::hit(&mut r, c, b, 25);
        step(&mut g, &mut r, 0);
        assert_eq!(r.get_untracked::<Player>(c).health, 75);
        r.get::<Player>(a).position = Some((999., 999.));
        let (killer, x, y) = if round == 3 { (b, a, c) } else { (a, b, d) };
        for victim in [x, y]
        {
            sigma_blueprint::hit(&mut r, victim, killer, 100);
            step(&mut g, &mut r, 0);
        }
        if round < 3
        {
            assert!(g.state().intermission);
            assert_eq!(g.state().winners, [a, c]);
            step(&mut g, &mut r, 2000);
        }
    }
    assert!(g.state().finished);
    assert_eq!(g.state().winner, "Rouge");
    assert_eq!(g.state().winners, [a, c]);
    assert_eq!(g.state().teams["Rouge"].wins, 2);
    assert_eq!(g.state().teams["Rouge"].score, 14);
    assert_eq!(
        r.get_untracked::<Stats>(c).hud["score"],
        "Rouge · 14 points"
    );
    assert_eq!(g.state().teams["Bleu"].score, 2);
}

#[test]
fn team_replacement_and_validation()
{
    assert!(Blueprint::parse(&TEAMS.replace("name: Bleu", "name: Rouge")).is_err());
    assert!(Blueprint::parse(&TEAMS.replace("x: 100", "x: invalid")).is_err());
    let (mut g, mut r, ids) = game(TEAMS, 3);
    r.destroy(ids[0]);
    step(&mut g, &mut r, 0);
    let replacement = add(&mut r);
    step(&mut g, &mut r, 0);
    assert_eq!(
        r.get_untracked::<Stats>(replacement).team.as_deref(),
        Some("Rouge")
    );
    assert_eq!(
        r.get_untracked::<Player>(replacement).position,
        Some((100., 150.))
    );
}

#[test]
fn team_winner_includes_eliminated_members_and_tied_leaders()
{
    let (mut g, mut r, ids) = game(TEAMS, 4);
    let [a, b, c, d] = ids[..]
    else
    {
        unreachable!()
    };
    for (attacker, victim) in [(b, c), (a, b), (a, d)]
    {
        sigma_blueprint::hit(&mut r, victim, attacker, 100);
        step(&mut g, &mut r, 0);
    }
    assert_eq!(g.state().winners, [a, c]);
    assert_eq!(r.get_untracked::<Stats>(c).wins, 1);
    let tied = TEAMS.replace("rounds: 3", "rounds: 1").replace(
        "type: declareWinner\n        target: actor",
        "type: declareWinner\n        target: leader",
    );
    let (mut g, mut r, ids) = game(&tied, 4);
    for id in [ids[1], ids[3]]
    {
        r.add(
            id,
            Damage {
                attacker: None,
                amount:   100,
            },
        );
        step(&mut g, &mut r, 0);
    }
    assert_eq!(g.state().winner, "Bleu, Rouge");
    assert_eq!(g.state().winners, ids);
}

const DUEL: &str = include_str!("fixtures/duel.yml");

#[test]
fn same_poll_admission_precedes_zero_delay_and_late_join_is_silent()
{
    let src = DUEL
        .replace("max: 2", "max: 5")
        .replace(
            "nodes:",
            r#"nodes:
  - id: joined
    type: event
    event: join
  - id: notice
    type: action
    actions:
      - type: broadcastMessage
        message: "joined {player}""#,
        )
        .replace("edges:", "edges:\n  - from: joined\n    to: notice");
    let (mut g, mut r, ids) = game(&src, 3);
    assert!(g.active());
    assert_eq!(
        g.messages(),
        ["joined J1", "joined J2", "joined J3", "En jeu · 3 joueurs"]
    );
    assert_eq!(r.entities_with::<Stats>().len(), 3);
    let late = add(&mut r);
    r.get::<Player>(late).name = "Léa".into();
    r.add(
        ids[0],
        Damage {
            attacker: Some(late),
            amount:   100,
        },
    );
    step(&mut g, &mut r, 0);
    assert_eq!(g.state().spectators, [late]);
    assert_eq!(g.state().names[&late], "Léa");
    assert_eq!(g.state().names[&ids[2]], "J3");
    assert!(g.messages().is_empty());
    assert!(!r.has::<Stats>(late));
    assert_eq!(r.get_untracked::<Stats>(ids[0]).hud["status"], "J1 · 3");
    assert_eq!(r.get_untracked::<Player>(ids[0]).health, 100);
    r.destroy(late);
    step(&mut g, &mut r, 0);
    assert!(g.state().spectators.is_empty());
    assert!(!g.state().names.contains_key(&late));
}

#[test]
fn spectators_wait_across_rounds_and_rejoin_after_results()
{
    let src = include_str!("fixtures/arena.yml")
        .replace("max: 2", "max: 6")
        .replace("rounds: 3", "rounds: 2\n  restart: 3");
    let (mut g, mut r, ids) = game(&src, 2);
    let a = add(&mut r);
    r.add(
        ids[1],
        Damage {
            attacker: Some(ids[0]),
            amount:   100,
        },
    );
    step(&mut g, &mut r, 0);
    assert!(g.state().intermission);
    let b = add(&mut r);
    step(&mut g, &mut r, 2000);
    assert_eq!(g.state().round, 2);
    assert_eq!(g.state().spectators, [a, b]);
    assert_eq!(r.entities_with::<Stats>().len(), 2);
    r.add(
        ids[1],
        Damage {
            attacker: Some(ids[0]),
            amount:   100,
        },
    );
    step(&mut g, &mut r, 0);
    assert!(g.state().finished);
    assert_eq!(g.state().remaining, 3);
    let c = add(&mut r);
    step(&mut g, &mut r, 2999);
    assert_eq!(g.state().remaining, 1);
    assert_eq!(g.state().spectators, [a, b, c]);
    assert_eq!(g.state().winners, [ids[0]]);
    step(&mut g, &mut r, 1);
    let state = g.state();
    assert!(!state.finished && !state.intermission);
    assert!(state.spectators.is_empty() && state.winners.is_empty() && state.winner.is_empty());
    assert_eq!(
        (
            state.phase.as_str(),
            state.round,
            state.remaining,
            state.round_time
        ),
        ("waiting", 1, 0, 0)
    );
    for id in state.names.keys()
    {
        assert_eq!(*r.get_untracked::<Stats>(*id), Stats::default());
        assert_eq!(r.get_untracked::<Player>(*id).health, 100);
    }
    assert_eq!(state.names.len(), 5);
    step(&mut g, &mut r, 0);
    assert!(g.active());
    assert_eq!(r.entities_with::<Stats>().len(), 5);
}

#[test]
fn full_match_rotates_players_and_resets_teams_variables_and_names()
{
    let src = TEAMS
        .replace("rounds: 3", "rounds: 1")
        .replace("every: 3", "every: 1");
    let (mut g, mut r, ids) = game(&src, 4);
    let waiting = add(&mut r);
    for id in [ids[1], ids[3]]
    {
        sigma_blueprint::hit(&mut r, id, ids[0], 100);
        step(&mut g, &mut r, 0);
    }
    assert!(g.state().finished);
    assert_eq!(g.state().remaining, 10);
    assert_ne!(g.state().variables["bonus"], "0");
    step(&mut g, &mut r, 10000);
    assert_eq!(g.state().variables["bonus"], "0");
    assert!(g
        .state()
        .teams
        .values()
        .all(|t| t.score == 0 && t.wins == 0));
    assert_eq!(g.state().spectators, [ids[3]]);
    assert!(!r.has::<Stats>(ids[3]));
    assert_eq!(g.state().names[&waiting], "J5");
    assert!(r.get_untracked::<Stats>(waiting).team.is_some());
    assert_eq!(r.entities_with::<Stats>().len(), 4);
    assert!(Blueprint::parse(&src.replace("rounds: 1", "restart: 0")).is_err());
}
