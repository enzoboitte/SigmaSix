import test from 'node:test';
import assert from 'node:assert/strict';
import { template, readScreen } from '../src/match.js';
import { Match } from '../src/simulation.js';
import { validateBlueprint, normalizeBlueprint } from '../src/blueprintSchema.js';
import { parse, dump } from '../src/yaml.js';

function setup(bp, n = 2) {
  const m = new Match(bp);
  for (let i = 0; i < n; i++) m.join();
  m.tick(m.remaining);
  return m;
}

test('le décompte est annulé sous le minimum, raccourci sans être rallongé et le plafond est respecté', () => {
  const bp = template();
  Object.assign(bp.rules, { max: 4, fastAt: 3, starting: 'prêts', playing: 'combat' });
  const m = new Match(bp);
  m.join();
  const p = m.join();
  m.tick(7);
  assert.equal(m.remaining, 23);
  m.leave(p);
  assert.equal(m.state, 'waiting');
  m.join();
  assert.equal(m.state, 'prêts');
  assert.equal(m.remaining, 30);
  m.join();
  assert.equal(m.remaining, 5);
  m.tick(3);
  m.join();
  m.join();
  assert.equal(m.players.length, 4);
  assert.equal(m.remaining, 2);
  m.tick(2);
  assert.equal(m.state, 'combat');
  assert.equal(m.roundTime, 0);
});

test('la prime revient au tueur et le dernier survivant gagne', () => {
  const m = setup(template(), 5);
  const [a, b, c, d, e] = m.players;
  for (const p of [b, c, d, e]) {
    m.damage(p, 100, a);
    m.run();
  }
  assert.equal(a.kills, 4);
  assert.equal(a.score, 10);
  assert.equal(b.score, 0);
  assert.equal(m.variables.bonus, 1);
  assert.equal(m.winner, 'J1');
  assert.equal(m.state, 'finished');
});

test('capture continue, sortie, nouvelle entrée et progression individuelle', () => {
  const m = setup(template('capture'));
  const [a, b] = m.players;
  m.move(a, 450, 300);
  m.tick(4);
  m.move(a, 451, 300);
  m.move(a, 410, 300);
  m.tick(4);
  assert.equal(a.score, 0);
  m.tick(6);
  assert.equal(a.score, 10);
  for (let i = 0; i < 2; i++) {
    m.move(a, null, null);
    m.move(a, 400, 300);
    m.tick(5);
  }
  assert.equal(a.score, 30);
  assert.equal(b.score, 0);
  assert.equal(m.winner, 'J1');
});

test('import UI imbriquée, variables, pause de branche et texte dynamique', () => {
  const bp = template();
  bp.ui = readScreen(
    'Elements:\n  - Type: Panel\n    Children:\n      - Type: Label\n        Id: status\n        Text: "{score} points"',
    'hud.yml',
  );
  bp.nodes.find((n) => n.id === 'welcome').actions = [
    { type: 'wait', amount: 3 },
    { type: 'setVariable', variable: 'bonus', value: 7 },
    {
      type: 'showText',
      element: 'status',
      target: 'all',
      message: '{player} · {state} · {bonus} · {roundTime}',
    },
  ];
  assert.deepEqual(validateBlueprint(bp), []);
  const m = setup(bp);
  const p = m.players[1];
  m.tick(2);
  assert.deepEqual(p.hud, {});
  m.tick(2);
  assert.equal(m.format(p.hud.status, p), 'J2 · playing · 7 · 4');
  m.action({ type: 'hideText', element: 'status', target: 'all' }, {});
  assert.deepEqual(p.hud, {});
});

test('conditions composées ET, OU, variables et états libres', () => {
  const m = setup(template());
  m.action({ type: 'setGameState', state: 'overtime' }, {});
  const c = {
    metric: 'state',
    state: 'overtime',
    tests: [{ key: 'bonus', op: '≥', value: '{players}' }],
    mode: 'all',
  };
  assert.equal(m.condition(c), false);
  c.mode = 'any';
  assert.equal(m.condition(c), true);
  assert.equal(m.condition({ metric: 'variable', variable: 'bonus', max: 0 }), true);
});

test('aller-retour YAML des modèles, libellés, identifiants et coordonnées', () => {
  for (const mode of ['battle', 'capture', 'empty']) {
    const bp = template(mode);
    bp.rules.waiting = 'off';
    bp.name = '123';
    const obj = parse(dump(bp));
    assert.deepEqual(validateBlueprint(obj), []);
    assert.deepEqual(normalizeBlueprint(obj), bp);
  }
  assert.equal(normalizeBlueprint({ edges: [{ label: false }] }).edges[0].label, 'false');
});

test('références invalides, zone et seuil hors limites', () => {
  const bp = template('capture');
  bp.rules.fastAt = 10;
  bp.nodes.find((n) => n.zone).zone.seconds = 0;
  bp.nodes
    .find((n) => n.id === 'points')
    .actions.push({ type: 'showText', element: 'unknown', message: '{absent}', target: 'actor' });
  assert.equal(validateBlueprint(bp).length, 4);
});

test('la simulation interrompt une boucle immédiate', () => {
  const bp = template();
  bp.edges.push({ from: 'welcome', to: 'welcome' });
  assert.throws(() => setup(bp), /Boucle/);
});

test('les paliers sont individuels, y compris si plusieurs kills arrivent avant le parcours', () => {
  const bp = template();
  bp.rules.max = 12;
  const c = bp.nodes.find((n) => n.id === 'streak').condition;
  const m = setup(bp, 12);
  const [a, b, ...others] = m.players;
  assert.equal(m.condition(c, a), false);
  for (const victim of others.slice(0, 7)) m.damage(victim, 100, a);
  for (const victim of others.slice(7, 9)) m.damage(victim, 100, b);
  m.run();
  assert.equal(a.score, 20);
  assert.equal(b.score, 0);
  m.damage(others[9], 100, b);
  m.run();
  assert.equal(b.score, 10);
  assert.equal(m.variables.bonus, 3);
  c.every = 0;
  assert.ok(validateBlueprint(bp).some((error) => error.includes('intervalle')));
});

test('arène exportée, écran intégré, placement et victoires sur trois manches', async () => {
  const { readFileSync } = await import('node:fs');
  const src = readFileSync(
    new URL('../../../crates/sigma_blueprint/tests/fixtures/arena.yml', import.meta.url),
    'utf8',
  );
  const bp = normalizeBlueprint(parse(src));
  assert.deepEqual(validateBlueprint(bp), []);
  assert.equal(parse(dump(bp)).ui.source, bp.ui.source);
  const m = setup(bp);
  const [a, b] = m.players;
  for (let i = 1; i <= 3; i++) {
    assert.equal(m.round, i);
    assert.ok(a.locked);
    assert.ok(
      [
        [100, 150],
        [500, 300],
      ].some(([x, y]) => Math.hypot(a.x - x, a.y - y) <= 40),
    );
    assert.equal(b.hp, 100);
    m.tick(2);
    assert.ok(!a.locked);
    m.damage(i === 3 ? a : b, 100, i === 3 ? b : a);
    m.run();
    if (i < 3) {
      assert.ok(m.intermission);
      m.tick(2);
    }
  }
  assert.equal(m.winner, 'J1');
  assert.equal(a.wins, 2);
});

test('équipes équilibrées, tir allié, score collectif et dernière équipe debout', async () => {
  const { readFileSync } = await import('node:fs');
  for (const path of [
    '../src/examples/teams.yml',
    '../../../crates/sigma_blueprint/tests/fixtures/arena.yml',
  ]) {
    const bp = parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
    assert.deepEqual(validateBlueprint(bp), []);
    for (const n of bp.nodes.filter((n) => n.type === 'action')) {
      assert.equal(n.actions.length, 1);
      assert.ok(bp.edges.some((e) => e.to === n.id));
    }
    if (!bp.rules.teams) continue;
    const m = setup(bp, 4);
    const [a, b, c, d] = m.players;
    assert.deepEqual(
      m.players.map((p) => p.team.name),
      ['Rouge', 'Bleu', 'Rouge', 'Bleu'],
    );
    assert.deepEqual([a.x, c.y, d.x], [100, 230, 500]);
    m.damage(c, 100, a);
    assert.equal(c.hp, 100);
    m.damage(b, 100, a);
    m.run();
    assert.equal(m.values(c).teamScore, 1);
    assert.equal(m.values(c).teamsAlive, 2);
    m.damage(d, 100, c);
    m.run();
    assert.equal(m.winner, 'Rouge');
    assert.deepEqual(m.winners, [a, c]);
    assert.equal(m.values(a).teamWins, 1);
    assert.equal(m.values(a).teamScore, 2);
    bp.rules.teams[0].spawns = [];
    assert.ok(validateBlueprint(bp).length);
  }
});

test('arrivées groupées, spectateurs et relance avec rotation à capacité pleine', () => {
  const bp = template();
  Object.assign(bp.rules, { max: 3, fastAt: 2, fastDelay: 0, restart: 2 });
  const m = new Match(bp);
  const [a, b, c] = m.joinBatch(3);
  assert.equal(m.players.length, 3);
  const late = m.join();
  assert.equal(m.values(a).players, 3);
  assert.deepEqual(m.spectators, [late]);
  m.damage(a, 100, late);
  assert.equal(a.hp, 100);
  m.damage(b, 100, a);
  m.run();
  m.damage(c, 100, a);
  m.run();
  assert.equal(m.winner, 'J1');
  m.tick(1);
  assert.equal(m.remaining, 1);
  m.tick(1);
  assert.equal(m.state, bp.rules.waiting);
  assert.equal(m.winner, '');
  assert.deepEqual(
    m.players.map((p) => p.name),
    ['J4', 'J1', 'J2'],
  );
  assert.deepEqual(
    m.spectators.map((p) => p.name),
    ['J3'],
  );
  assert.ok(m.players.every((p) => p.hp === 100 && !p.kills && !p.wins));
  m.tick(1);
  assert.ok(m.active);
  m.joinBatch(20);
  assert.equal(m.spectators.length, 13);
  assert.equal(m.join(), undefined);
  bp.rules.restart = 0;
  assert.ok(validateBlueprint(bp).some((e) => e.includes('relance')));
});
