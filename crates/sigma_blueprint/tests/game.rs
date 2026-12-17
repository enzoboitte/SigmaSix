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
    add(&mut r);
    add(&mut r);
    assert!(g.update(&mut r, Duration::ZERO).is_err());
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
