/**
 * Tests du schéma du graphe de mini-jeux (`src/blueprintSchema.js`).
 *
 * Couvre :
 * - la normalisation des valeurs chargées (types, valeurs par défaut,
 *   bornes, clés inconnues conservées) ;
 * - la validation (erreurs attendues : version, name, nœuds, arêtes,
 *   cohérence du graphe) ;
 * - `loadBlueprint()` qui combine les deux ;
 * - `createDefaultBlueprint()` (copie fraîche du graphe par défaut).
 *
 * Lancement : `node --test tests/blueprintSchema.test.mjs`
 */

import test from 'node:test';
import assert from 'node:assert/strict';

import {
  SCHEMA_VERSION,
  NODE_TYPES,
  NODE_TYPE_LIST,
  EDGE_LABELS,
  CONDITION_METRICS,
  ACTION_TYPES,
  ACTION_PARAMS,
  TARGETS,
  GAME_STATES,
  LIMITS,
  DEFAULT_BLUEPRINT,
  createAction,
  createDefaultBlueprint,
  normalizeBlueprint,
  validateBlueprint,
  loadBlueprint,
} from '../src/blueprintSchema.js';

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

/** Graphe minimal valide : start -> end. */
function minimalBlueprint(overrides = {}) {
  return {
    version: SCHEMA_VERSION,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [{ from: 'start', to: 'end', label: null }],
    ...overrides,
  };
}

/** Graphe avec un nœud de condition. */
function conditionBlueprint(condition = { metric: 'kills', min: 3, max: null }) {
  return minimalBlueprint({
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'check', type: NODE_TYPES.CONDITION, label: 'Condition', condition },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'check', label: null },
      { from: 'check', to: 'end', label: EDGE_LABELS.TRUE },
    ],
  });
}

/* ------------------------------------------------------------------ */
/* createDefaultBlueprint                                              */
/* ------------------------------------------------------------------ */

test('createDefaultBlueprint : copie fraîche du graphe par défaut', () => {
  const bp = createDefaultBlueprint();

  assert.equal(bp.version, SCHEMA_VERSION);
  assert.equal(bp.name, DEFAULT_BLUEPRINT.name);
  assert.ok(Array.isArray(bp.nodes));
  assert.ok(Array.isArray(bp.edges));

  // Le graphe par défaut contient les 4 types de nœuds.
  const types = bp.nodes.map((n) => n.type);
  assert.ok(types.includes(NODE_TYPES.START));
  assert.ok(types.includes(NODE_TYPES.CONDITION));
  assert.ok(types.includes(NODE_TYPES.ACTION));
  assert.ok(types.includes(NODE_TYPES.END));

  // Deux copies distinctes : pas de partage d'objet.
  const bp2 = createDefaultBlueprint();
  assert.notEqual(bp, bp2);
  assert.notEqual(bp.nodes, bp2.nodes);
  assert.notEqual(bp.edges, bp2.edges);
  bp.nodes[0].label = 'modifié';
  assert.notEqual(bp.nodes[0].label, bp2.nodes[0].label);

  // Les listes d'actions sont copiées en profondeur.
  const a1 = bp.nodes.find((n) => n.actions);
  const a2 = bp2.nodes.find((n) => n.id === a1.id);
  assert.ok(a1.actions.length >= 2);
  assert.notEqual(a1.actions, a2.actions);
  a1.actions[0].type = 'wait';
  assert.notEqual(a2.actions[0].type, 'wait');
  assert.ok(!Object.isFrozen(a1.actions[0]));
});

test('createDefaultBlueprint : graphe sans boucle', () => {
  const bp = createDefaultBlueprint();
  const next = new Map();
  for (const e of bp.edges) next.set(e.from, [...(next.get(e.from) ?? []), e.to]);
  const visiting = new Set();
  const hasCycle = (id) => {
    if (visiting.has(id)) return true;
    visiting.add(id);
    const cyc = (next.get(id) ?? []).some(hasCycle);
    visiting.delete(id);
    return cyc;
  };
  assert.equal(hasCycle('start'), false);
});

test('createDefaultBlueprint : le graphe par défaut est valide', () => {
  const errors = validateBlueprint(createDefaultBlueprint());
  assert.deepEqual(errors, []);
});

/* ------------------------------------------------------------------ */
/* normalizeBlueprint                                                  */
/* ------------------------------------------------------------------ */

test('normalizeBlueprint : types et valeurs par défaut', () => {
  const raw = {
    version: '1', // chaîne numérique -> entier
    name: '  Mon jeu  ', // trim
    nodes: [
      { id: 'start', type: 'start' },
      { id: 'check', type: 'condition', condition: { metric: 'kills', min: '2', max: '10' } },
      { type: 'action', actions: [{ type: 'giveItem', item: ' épée ', amount: '3' }] }, // id absent -> node-3
      { id: 'end', type: 'end', label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'check' },
      { from: 'check', to: 'end', label: 'TRUE' }, // majuscules -> minuscules
    ],
  };

  const bp = normalizeBlueprint(raw);

  assert.equal(bp.version, 1);
  assert.equal(bp.name, 'Mon jeu');

  assert.equal(bp.nodes[0].id, 'start');
  assert.equal(bp.nodes[0].label, ''); // label par défaut

  assert.equal(bp.nodes[1].condition.metric, 'kills');
  assert.equal(bp.nodes[1].condition.min, 2); // chaîne -> entier
  assert.equal(bp.nodes[1].condition.max, 10);

  assert.equal(bp.nodes[2].id, 'node-3'); // id de repli basé sur l'index
  assert.equal(bp.nodes[2].type, NODE_TYPES.ACTION);
  assert.deepEqual(bp.nodes[2].actions, [
    { type: 'giveItem', item: 'épée', amount: 3, target: 'random' },
  ]);

  assert.equal(bp.edges[0].label, null); // pas de libellé -> null
  assert.equal(bp.edges[1].label, 'true'); // normalisé en minuscules
});

test('normalizeBlueprint : bornes des conditions (clamp)', () => {
  const bp = normalizeBlueprint(
    conditionBlueprint({ metric: 'kills', min: -5, max: 999 }),
  );
  const cond = bp.nodes.find((n) => n.type === NODE_TYPES.CONDITION).condition;
  assert.equal(cond.min, LIMITS.kills.min); // 0
  assert.equal(cond.max, LIMITS.kills.max); // 64
});

test('normalizeBlueprint : métrique et type inconnus -> valeurs par défaut', () => {
  const bp = normalizeBlueprint({
    version: 1,
    name: 'x',
    nodes: [
      { id: 'c', type: 'condition', condition: { metric: 'inconnue' } },
      { id: 'a', type: 'type-inconnu' },
    ],
    edges: [],
  });

  assert.equal(bp.nodes[0].condition.metric, CONDITION_METRICS[0]);
  assert.equal(bp.nodes[0].condition.min, null);
  assert.equal(bp.nodes[0].condition.max, null);

  assert.equal(bp.nodes[1].type, NODE_TYPES.ACTION);
  assert.deepEqual(bp.nodes[1].actions, [createAction(ACTION_TYPES[0])]);
});

test('normalizeBlueprint : bornes génériques pour score et roundTime', () => {
  const bp = normalizeBlueprint(conditionBlueprint({ metric: 'score', min: 500, max: 1e6 }));
  const cond = bp.nodes.find((n) => n.type === NODE_TYPES.CONDITION).condition;
  assert.equal(cond.min, 500);
  assert.equal(cond.max, LIMITS.conditionValue.max);
});

test('normalizeBlueprint : ancien champ « action » converti en liste', () => {
  const bp = normalizeBlueprint({
    version: 1,
    name: 'x',
    nodes: [{ id: 'a', type: 'action', action: 'killPlayer', note: 'garde' }],
    edges: [],
  });
  const node = bp.nodes[0];
  assert.deepEqual(node.actions, [{ type: 'killPlayer', amount: 1, target: 'random' }]);
  assert.ok(!('action' in node));
  assert.equal(node.note, 'garde');
});

test('normalizeBlueprint : actions bornées, complétées, limitées à 20', () => {
  const bp = normalizeBlueprint({
    version: 1,
    name: 'x',
    nodes: [
      { id: 'a', type: 'action', actions: [] },
      {
        id: 'b',
        type: 'action',
        actions: [
          { type: 'damagePlayer', amount: -4, target: 'personne' },
          { type: 'setGameState', state: 'NIMPORTE' },
          { type: 'broadcastMessage', message: 'Salut', extra: 1 },
          'wait',
        ],
      },
      { id: 'c', type: 'action', actions: Array.from({ length: 30 }, () => ({ type: 'wait' })) },
    ],
    edges: [],
  });
  assert.deepEqual(bp.nodes[0].actions, [createAction('killPlayer')]);
  const [dmg, state, msg, wait] = bp.nodes[1].actions;
  assert.deepEqual(dmg, { type: 'damagePlayer', amount: 1, target: 'random' });
  assert.deepEqual(state, { type: 'setGameState', state: 'PLAYING' });
  assert.deepEqual(msg, { type: 'broadcastMessage', message: 'Salut', extra: 1 });
  assert.deepEqual(wait, { type: 'wait', amount: 1 });
  assert.equal(bp.nodes[2].actions.length, LIMITS.actions.max);
});

test('createAction : valeurs par défaut selon ACTION_PARAMS', () => {
  assert.ok(Object.isFrozen(ACTION_TYPES));
  assert.ok(Object.isFrozen(ACTION_PARAMS));
  for (const type of ACTION_TYPES) {
    const a = createAction(type);
    assert.equal(a.type, type);
    assert.deepEqual(Object.keys(a).slice(1).sort(), [...ACTION_PARAMS[type]].sort());
    if ('amount' in a) assert.equal(a.amount, 1);
    if ('target' in a) assert.ok(TARGETS.includes(a.target));
    if ('state' in a) assert.ok(GAME_STATES.includes(a.state));
  }
  assert.notEqual(createAction('wait'), createAction('wait'));
  assert.equal(createAction('inconnu').type, 'killPlayer');
});

test('normalizeBlueprint : bornes optionnelles absentes -> null', () => {
  const bp = normalizeBlueprint(
    conditionBlueprint({ metric: 'days', min: undefined, max: '' }),
  );
  const cond = bp.nodes.find((n) => n.type === NODE_TYPES.CONDITION).condition;
  assert.equal(cond.min, null);
  assert.equal(cond.max, null);
});

test('normalizeBlueprint : clés inconnues conservées', () => {
  const bp = normalizeBlueprint({
    version: 1,
    name: 'x',
    custom: 'racine',
    nodes: [{ id: 'a', type: 'start', note: 'nœud' }],
    edges: [],
  });

  assert.equal(bp.custom, 'racine');
  assert.equal(bp.nodes[0].note, 'nœud');
});

test('normalizeBlueprint : entrée invalide -> blueprint vide exploitable', () => {
  for (const bad of [null, undefined, 42, 'texte', []]) {
    const bp = normalizeBlueprint(bad);
    assert.ok(bp && typeof bp === 'object');
    assert.ok(Array.isArray(bp.nodes));
    assert.ok(Array.isArray(bp.edges));
    assert.equal(bp.nodes.length, 0);
    assert.equal(bp.edges.length, 0);
  }
});

test('normalizeBlueprint : nœuds/edges non-objets normalisés sans erreur', () => {
  const bp = normalizeBlueprint({
    version: 1,
    name: 'x',
    nodes: ['oops', 42, null],
    edges: ['pas une carte', null],
  });

  assert.equal(bp.nodes.length, 3);
  for (const node of bp.nodes) {
    assert.equal(typeof node.id, 'string');
    assert.ok(NODE_TYPE_LIST.includes(node.type));
  }
  assert.equal(bp.edges.length, 2);
  for (const edge of bp.edges) {
    assert.equal(typeof edge.from, 'string');
    assert.equal(typeof edge.to, 'string');
    assert.ok(
      edge.label === null ||
        edge.label === EDGE_LABELS.TRUE ||
        edge.label === EDGE_LABELS.FALSE,
    );
  }
});

/* ------------------------------------------------------------------ */
/* validateBlueprint                                                   */
/* ------------------------------------------------------------------ */

test('validateBlueprint : graphe minimal valide -> aucune erreur', () => {
  assert.deepEqual(validateBlueprint(minimalBlueprint()), []);
});

test('validateBlueprint : entrée non-objet', () => {
  const errors = validateBlueprint(null);
  assert.equal(errors.length, 1);
  assert.match(errors[0], /carte YAML/);
});

test('validateBlueprint : version manquante ou invalide', () => {
  const noVersion = minimalBlueprint();
  delete noVersion.version;
  assert.match(validateBlueprint(noVersion).join('\n'), /version/);

  const badVersion = minimalBlueprint({ version: 'un' });
  assert.match(validateBlueprint(badVersion).join('\n'), /version/);

  const futureVersion = minimalBlueprint({ version: SCHEMA_VERSION + 1 });
  assert.match(validateBlueprint(futureVersion).join('\n'), /non supportée/);
});

test('validateBlueprint : name manquant ou vide', () => {
  const noName = minimalBlueprint();
  delete noName.name;
  assert.match(validateBlueprint(noName).join('\n'), /name/);

  const emptyName = minimalBlueprint({ name: '   ' });
  assert.match(validateBlueprint(emptyName).join('\n'), /name/);
});

test('validateBlueprint : nodes manquant ou vide', () => {
  const noNodes = minimalBlueprint();
  delete noNodes.nodes;
  assert.match(validateBlueprint(noNodes).join('\n'), /nodes/);

  const emptyNodes = minimalBlueprint({ nodes: [] });
  assert.match(validateBlueprint(emptyNodes).join('\n'), /au moins/);
});

test('validateBlueprint : identifiants en double', () => {
  const bp = minimalBlueprint({
    nodes: [
      { id: 'start', type: NODE_TYPES.START },
      { id: 'start', type: NODE_TYPES.END },
    ],
    edges: [],
  });
  assert.match(validateBlueprint(bp).join('\n'), /double/);
});

test('validateBlueprint : type de nœud inconnu', () => {
  const bp = minimalBlueprint({
    nodes: [
      { id: 'start', type: NODE_TYPES.START },
      { id: 'x', type: 'portail' },
      { id: 'end', type: NODE_TYPES.END },
    ],
    edges: [],
  });
  assert.match(validateBlueprint(bp).join('\n'), /type inconnu/);
});

test('validateBlueprint : condition invalide (métrique, bornes, min>max)', () => {
  const badMetric = conditionBlueprint({ metric: 'portails' });
  assert.match(validateBlueprint(badMetric).join('\n'), /métrique inconnue/);

  const noCondition = minimalBlueprint({
    nodes: [
      { id: 'start', type: NODE_TYPES.START },
      { id: 'c', type: NODE_TYPES.CONDITION },
      { id: 'end', type: NODE_TYPES.END },
    ],
    edges: [],
  });
  assert.match(validateBlueprint(noCondition).join('\n'), /condition/);

  const outOfBounds = conditionBlueprint({ metric: 'kills', min: -1, max: null });
  assert.match(validateBlueprint(outOfBounds).join('\n'), /hors bornes/);

  const minGtMax = conditionBlueprint({ metric: 'kills', min: 5, max: 2 });
  assert.match(validateBlueprint(minGtMax).join('\n'), /supérieur/);
});

/** Graphe avec un nœud d'action portant la liste donnée. */
function actionBlueprint(actions) {
  return minimalBlueprint({
    nodes: [
      { id: 'start', type: NODE_TYPES.START },
      { id: 'a', type: NODE_TYPES.ACTION, actions },
      { id: 'end', type: NODE_TYPES.END },
    ],
    edges: [],
  });
}

test('validateBlueprint : actions manquantes ou inconnues', () => {
  assert.match(validateBlueprint(actionBlueprint(undefined)).join('\n'), /actions/);
  assert.match(validateBlueprint(actionBlueprint([])).join('\n'), /actions/);
  assert.match(
    validateBlueprint(actionBlueprint([createAction('wait'), { type: 'vol' }])).join('\n'),
    /Nœud 2, action 2 : action inconnue/,
  );
});

test('validateBlueprint : paramètres d\'action invalides', () => {
  const check = (action, re) =>
    assert.match(validateBlueprint(actionBlueprint([action])).join('\n'), re);
  check({ type: 'killPlayer', amount: 0, target: 'random' }, /action 1 : « amount »/);
  check({ type: 'wait', amount: 1.5 }, /amount/);
  check({ type: 'healPlayer', amount: 1, target: 'voisin' }, /cible invalide/);
  check({ type: 'setGameState', state: 'PAUSE' }, /état de partie invalide/);
  check({ type: 'giveItem', item: '  ', amount: 1 }, /item/);
  check({ type: 'removeItem', amount: 1 }, /item/);
  assert.deepEqual(
    validateBlueprint(actionBlueprint(ACTION_TYPES.map((t) => createAction(t)))),
    [],
  );
});

test('validateBlueprint : arêtes (nœud inconnu, auto-boucle, libellé invalide)', () => {
  const unknownTarget = minimalBlueprint({
    edges: [{ from: 'start', to: 'fantome', label: null }],
  });
  assert.match(validateBlueprint(unknownTarget).join('\n'), /fantome/);

  const selfLoop = minimalBlueprint({
    edges: [{ from: 'start', to: 'start', label: null }],
  });
  assert.match(validateBlueprint(selfLoop).join('\n'), /boucler/);

  const badLabel = minimalBlueprint({
    edges: [{ from: 'start', to: 'end', label: 'peut-être' }],
  });
  assert.match(validateBlueprint(badLabel).join('\n'), /libellé invalide/);
});

test('validateBlueprint : absence de nœud start ou end', () => {
  const noStart = minimalBlueprint({
    nodes: [{ id: 'end', type: NODE_TYPES.END }],
    edges: [],
  });
  assert.match(validateBlueprint(noStart).join('\n'), /start/);

  const noEnd = minimalBlueprint({
    nodes: [{ id: 'start', type: NODE_TYPES.START }],
    edges: [],
  });
  assert.match(validateBlueprint(noEnd).join('\n'), /end/);
});

/* ------------------------------------------------------------------ */
/* loadBlueprint                                                       */
/* ------------------------------------------------------------------ */

test('loadBlueprint : normalise puis valide en une passe', () => {
  const { blueprint, errors } = loadBlueprint({
    version: '1',
    name: 'Chargé',
    nodes: [
      { id: 'start', type: 'start' },
      { id: 'end', type: 'end' },
    ],
    edges: [{ from: 'start', to: 'end' }],
  });

  assert.equal(blueprint.version, 1);
  assert.equal(blueprint.name, 'Chargé');
  assert.deepEqual(errors, []);
});

test('loadBlueprint : renvoie un blueprint exploitable même avec erreurs', () => {
  const { blueprint, errors } = loadBlueprint({
    version: 1,
    name: 'Cassé',
    nodes: [{ id: 'start', type: 'start' }],
    edges: [{ from: 'start', to: 'fantome' }],
  });

  assert.ok(blueprint && Array.isArray(blueprint.nodes));
  assert.ok(errors.length > 0);
  assert.match(errors.join('\n'), /fantome/);
});