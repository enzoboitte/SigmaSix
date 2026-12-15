/**
 * Tests du moteur d'évaluation du graphe (`src/blueprintEval.js`).
 *
 * Couvre :
 * - `evaluateCondition(node, gameState)` : comparaison aux bornes min/max,
 *   métrique absente = 0, nœud non-condition = true, condition sans
 *   métrique = false ;
 * - `evaluateBlueprint(blueprint, gameState)` : parcours linéaire
 *   start → condition → end avec choix de l'arête selon le résultat,
 *   nœud end qui termine le parcours, boucle détectée avec erreur,
 *   nœud inatteignable signalé, arête cassée, nœud sans issue,
 *   absence de nœud start ;
 * - la simulation des listes d'actions (état final, journal) ;
 * - la détection des boucles infinies (même nœud + même état) et les
 *   boucles autorisées quand l'état change ;
 * - le graphe par défaut (`createDefaultBlueprint`), sans boucle.
 *
 * Lancement : `node --test tests/blueprintEval.test.mjs`
 */

import test from 'node:test';
import assert from 'node:assert/strict';

import {
  NODE_TYPES,
  EDGE_LABELS,
  createDefaultBlueprint,
} from '../src/blueprintSchema.js';

import {
  MAX_STEPS,
  evaluateCondition,
  evaluateBlueprint,
  createInitialState,
  applyAction,
} from '../src/blueprintEval.js';

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

/** Nœud de condition avec des bornes optionnelles. */
function conditionNode(condition) {
  return { id: 'check', type: NODE_TYPES.CONDITION, label: 'Condition', condition };
}

/** Graphe linéaire : start -> check -> (true) end / (false) end. */
function linearBlueprint(condition = { metric: 'kills', min: 3, max: null }) {
  return {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      conditionNode(condition),
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'check', label: null },
      { from: 'check', to: 'end', label: EDGE_LABELS.TRUE },
      { from: 'check', to: 'end', label: EDGE_LABELS.FALSE },
    ],
  };
}

/** Identifiants d'un parcours (liste de nœuds). */
function pathIds(result) {
  return result.path.map((n) => n.id);
}

/* ------------------------------------------------------------------ */
/* evaluateCondition                                                   */
/* ------------------------------------------------------------------ */

test('evaluateCondition : condition vraie selon min', () => {
  const node = conditionNode({ metric: 'kills', min: 3, max: null });
  assert.equal(evaluateCondition(node, { kills: 3 }), true);
  assert.equal(evaluateCondition(node, { kills: 5 }), true);
});

test('evaluateCondition : condition fausse si valeur < min', () => {
  const node = conditionNode({ metric: 'kills', min: 3, max: null });
  assert.equal(evaluateCondition(node, { kills: 2 }), false);
  assert.equal(evaluateCondition(node, { kills: 0 }), false);
});

test('evaluateCondition : condition vraie selon max', () => {
  const node = conditionNode({ metric: 'deaths', min: null, max: 2 });
  assert.equal(evaluateCondition(node, { deaths: 2 }), true);
  assert.equal(evaluateCondition(node, { deaths: 0 }), true);
});

test('evaluateCondition : condition fausse si valeur > max', () => {
  const node = conditionNode({ metric: 'deaths', min: null, max: 2 });
  assert.equal(evaluateCondition(node, { deaths: 3 }), false);
});

test('evaluateCondition : min et max ensemble (plage inclusive)', () => {
  const node = conditionNode({ metric: 'days', min: 1, max: 5 });
  assert.equal(evaluateCondition(node, { days: 1 }), true);
  assert.equal(evaluateCondition(node, { days: 3 }), true);
  assert.equal(evaluateCondition(node, { days: 5 }), true);
  assert.equal(evaluateCondition(node, { days: 0 }), false);
  assert.equal(evaluateCondition(node, { days: 6 }), false);
});

test('evaluateCondition : métrique absente de l\'état = 0', () => {
  const node = conditionNode({ metric: 'kills', min: 1, max: null });
  // Aucune métrique dans l'état : valeur 0 < min -> false.
  assert.equal(evaluateCondition(node, {}), false);
  assert.equal(evaluateCondition(node), false); // état par défaut
  // min = 0 : 0 >= 0 -> true.
  const nodeZero = conditionNode({ metric: 'kills', min: 0, max: null });
  assert.equal(evaluateCondition(nodeZero, {}), true);
  // Valeur non numérique (ex. chaîne) -> traitée comme 0.
  assert.equal(evaluateCondition(node, { kills: 'beaucoup' }), false);
});

test('evaluateCondition : nœud non-condition = true', () => {
  for (const type of [NODE_TYPES.START, NODE_TYPES.ACTION, NODE_TYPES.END]) {
    const node = { id: 'x', type, label: '' };
    assert.equal(evaluateCondition(node, {}), true, `type ${type}`);
  }
});

test('evaluateCondition : condition sans métrique = false', () => {
  const noMetric = { id: 'c', type: NODE_TYPES.CONDITION, label: '' };
  assert.equal(evaluateCondition(noMetric, { kills: 5 }), false);

  const emptyMetric = conditionNode({ metric: '', min: null, max: null });
  assert.equal(evaluateCondition(emptyMetric, { kills: 5 }), false);

  const nullMetric = conditionNode({ metric: null, min: null, max: null });
  assert.equal(evaluateCondition(nullMetric, { kills: 5 }), false);
});

test('evaluateCondition : entrée invalide = false', () => {
  assert.equal(evaluateCondition(null), false);
  assert.equal(evaluateCondition(undefined), false);
  assert.equal(evaluateCondition('texte'), false);
  assert.equal(evaluateCondition(42), false);
});

/* ------------------------------------------------------------------ */
/* evaluateBlueprint : parcours linéaire start -> condition -> end     */
/* ------------------------------------------------------------------ */

test('evaluateBlueprint : parcours start -> condition -> end (condition vraie)', () => {
  const bp = linearBlueprint({ metric: 'kills', min: 3, max: null });
  const result = evaluateBlueprint(bp, { kills: 5 });

  assert.deepEqual(pathIds(result), ['start', 'check', 'end']);
  assert.equal(result.currentNode.id, 'end');
  assert.deepEqual(result.errors, []);
});

test('evaluateBlueprint : suit l\'arête false quand la condition échoue', () => {
  // Deux sorties distinctes pour rendre le choix d'arête observable.
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      conditionNode({ metric: 'kills', min: 3, max: null }),
      { id: 'oui', type: NODE_TYPES.ACTION, label: 'Oui', action: 'killPlayer' },
      { id: 'non', type: NODE_TYPES.ACTION, label: 'Non', action: 'advanceDay' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'check', label: null },
      { from: 'check', to: 'oui', label: EDGE_LABELS.TRUE },
      { from: 'check', to: 'non', label: EDGE_LABELS.FALSE },
      { from: 'oui', to: 'end', label: null },
      { from: 'non', to: 'end', label: null },
    ],
  };

  const vrai = evaluateBlueprint(bp, { kills: 5 });
  assert.deepEqual(pathIds(vrai), ['start', 'check', 'oui', 'end']);
  // « non » n'est pas atteint sur ce parcours : il est signalé inatteignable.
  assert.match(vrai.errors.join('\n'), /inatteignable/);
  assert.match(vrai.errors.join('\n'), /non/);

  const faux = evaluateBlueprint(bp, { kills: 1 });
  assert.deepEqual(pathIds(faux), ['start', 'check', 'non', 'end']);
  // « oui » n'est pas atteint sur ce parcours : il est signalé inatteignable.
  assert.match(faux.errors.join('\n'), /inatteignable/);
  assert.match(faux.errors.join('\n'), /oui/);
});

test('evaluateBlueprint : le nœud end termine le parcours', () => {
  // Un nœud « end » au milieu du graphe stoppe le parcours même s'il
  // reste des arêtes sortantes.
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
      { id: 'suite', type: NODE_TYPES.ACTION, label: 'Suite', action: 'advanceDay' },
    ],
    edges: [
      { from: 'start', to: 'end', label: null },
      { from: 'end', to: 'suite', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start', 'end']);
  assert.equal(result.currentNode.id, 'end');
  // « suite » n'est pas atteint (le parcours s'arrête à « end ») :
  // il est signalé inatteignable.
  assert.match(result.errors.join('\n'), /inatteignable/);
  assert.match(result.errors.join('\n'), /suite/);
});

test('evaluateBlueprint : nœud action traversé sans condition', () => {
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'a1', type: NODE_TYPES.ACTION, label: 'Action 1', action: 'killPlayer' },
      { id: 'a2', type: NODE_TYPES.ACTION, label: 'Action 2', action: 'advanceDay' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'a1', label: null },
      { from: 'a1', to: 'a2', label: null },
      { from: 'a2', to: 'end', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start', 'a1', 'a2', 'end']);
  assert.deepEqual(result.errors, []);
});

/* ------------------------------------------------------------------ */
/* evaluateBlueprint : erreurs                                         */
/* ------------------------------------------------------------------ */

test('evaluateBlueprint : boucle infinie (même nœud, même état) détectée', () => {
  // a -> b -> a : les soins ne modifient pas l'état -> boucle infinie.
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'a', type: NODE_TYPES.ACTION, label: 'A', actions: [{ type: 'healPlayer', amount: 1 }] },
      { id: 'b', type: NODE_TYPES.ACTION, label: 'B', actions: [] },
    ],
    edges: [
      { from: 'start', to: 'a', label: null },
      { from: 'a', to: 'b', label: null },
      { from: 'b', to: 'a', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start', 'a', 'b']);
  assert.equal(result.currentNode.id, 'a');
  assert.match(result.errors.join('\n'), /boucle infinie/i);
  assert.match(result.errors.join('\n'), /« a »/);
});

test('evaluateBlueprint : boucle autorisée quand l\'état change', () => {
  // start -> check (playersAlive <= 1 ?) -> false: kill 1 -> check ...
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      conditionNode({ metric: 'playersAlive', min: null, max: 1 }),
      { id: 'kill', type: NODE_TYPES.ACTION, label: 'Tuer', actions: [{ type: 'killPlayer', amount: 1, target: 'random' }] },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'check', label: null },
      { from: 'check', to: 'end', label: EDGE_LABELS.TRUE },
      { from: 'check', to: 'kill', label: EDGE_LABELS.FALSE },
      { from: 'kill', to: 'check', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, { playersAlive: 4 });
  assert.deepEqual(result.errors, []);
  assert.equal(result.currentNode.id, 'end');
  assert.deepEqual(pathIds(result), ['start', 'check', 'kill', 'check', 'kill', 'check', 'kill', 'check', 'end']);
  assert.equal(result.finalState.playersAlive, 1);
  assert.equal(result.finalState.kills, 3);
  assert.equal(result.finalState.deaths, 3);
});

test('evaluateBlueprint : boucle à état toujours changeant bornée par MAX_STEPS', () => {
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'a', type: NODE_TYPES.ACTION, label: 'A', actions: [{ type: 'advanceDay', amount: 1 }] },
    ],
    edges: [
      { from: 'start', to: 'a', label: null },
      { from: 'a', to: 'a', label: null },
    ],
  };
  const result = evaluateBlueprint(bp, {});
  assert.equal(result.path.length, MAX_STEPS);
  assert.match(result.errors.join('\n'), new RegExp(String(MAX_STEPS)));
});

test('evaluateBlueprint : nœud inatteignable signalé', () => {
  // « isole » n'est jamais atteint depuis start.
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
      { id: 'isole', type: NODE_TYPES.ACTION, label: 'Isolé', action: 'killPlayer' },
    ],
    edges: [
      { from: 'start', to: 'end', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start', 'end']);
  assert.ok(result.errors.length > 0);
  assert.match(result.errors.join('\n'), /inatteignable/i);
  assert.match(result.errors.join('\n'), /isole/);
});

test('evaluateBlueprint : arête cassée (cible introuvable)', () => {
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'fantome', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start']);
  assert.equal(result.currentNode.id, 'start');
  assert.ok(result.errors.length > 0);
  assert.match(result.errors.join('\n'), /fantome/);
});

test('evaluateBlueprint : nœud sans issue (hors end)', () => {
  // « cul-de-sac » n'a aucune arête sortante.
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      { id: 'cul', type: NODE_TYPES.ACTION, label: 'Cul-de-sac', action: 'killPlayer' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'cul', label: null },
    ],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(pathIds(result), ['start', 'cul']);
  assert.equal(result.currentNode.id, 'cul');
  assert.ok(result.errors.length > 0);
  assert.match(result.errors.join('\n'), /cul/);
  assert.match(result.errors.join('\n'), /aucune arête sortante/);
});

test('evaluateBlueprint : absence de nœud start', () => {
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'a', type: NODE_TYPES.ACTION, label: 'A', action: 'killPlayer' },
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [{ from: 'a', to: 'end', label: null }],
  };

  const result = evaluateBlueprint(bp, {});
  assert.deepEqual(result.path, []);
  assert.equal(result.currentNode, null);
  assert.ok(result.errors.length > 0);
  assert.match(result.errors.join('\n'), /start/);
});

test('evaluateBlueprint : entrée invalide -> erreur, pas d\'exception', () => {
  for (const bad of [null, undefined, 42, 'texte', []]) {
    const result = evaluateBlueprint(bad, {});
    assert.ok(result && Array.isArray(result.path));
    assert.equal(result.currentNode, null);
    assert.ok(result.errors.length > 0);
  }
});

/* ------------------------------------------------------------------ */
/* Simulation des actions                                              */
/* ------------------------------------------------------------------ */

test('createInitialState : valeurs par défaut et surcharge', () => {
  const def = createInitialState();
  assert.equal(def.days, 1);
  assert.equal(def.kills, 0);
  assert.equal(def.deaths, 0);
  assert.equal(def.playersAlive, 8);
  assert.equal(def.score, 0);
  assert.equal(def.roundTime, 0);
  assert.equal(def.gameState, 'PLAYING');
  assert.equal(def.winner, null);
  assert.deepEqual(def.items, {});
  assert.deepEqual(def.messages, []);

  const custom = createInitialState({ kills: 3, playersAlive: 2, gameState: 'MENU', days: 'x' });
  assert.equal(custom.kills, 3);
  assert.equal(custom.playersAlive, 2);
  assert.equal(custom.gameState, 'MENU');
  assert.equal(custom.days, 1);
});

test('applyAction : effets de chaque type d\'action', () => {
  const s = createInitialState({ playersAlive: 3 });
  assert.equal(applyAction(s, { type: 'killPlayer', amount: 2, target: 'random' }), 'Tuer 2 joueur(s) (random)');
  assert.deepEqual([s.kills, s.deaths, s.playersAlive], [2, 2, 1]);
  applyAction(s, { type: 'killPlayer', amount: 5 });
  assert.equal(s.playersAlive, 0);
  applyAction(s, { type: 'eliminatePlayer', amount: 1 });
  assert.deepEqual([s.kills, s.deaths, s.playersAlive], [7, 8, 0]);
  applyAction(s, { type: 'revivePlayer', amount: 10 });
  assert.deepEqual([s.deaths, s.playersAlive], [0, 10]);
  applyAction(s, { type: 'advanceDay', amount: 2 });
  assert.equal(s.days, 3);
  applyAction(s, { type: 'addScore', amount: 50 });
  assert.equal(s.score, 50);
  applyAction(s, { type: 'wait', amount: 30 });
  assert.equal(s.roundTime, 30);
  applyAction(s, { type: 'giveItem', item: 'couteau', amount: 2 });
  applyAction(s, { type: 'removeItem', item: 'couteau', amount: 1 });
  assert.deepEqual(s.items, { couteau: 1 });
  applyAction(s, { type: 'removeItem', item: 'couteau', amount: 3 });
  assert.deepEqual(s.items, {});
  applyAction(s, { type: 'setGameState', state: 'RESULTS' });
  assert.equal(s.gameState, 'RESULTS');
  applyAction(s, { type: 'declareWinner', target: 'alive' });
  assert.equal(s.winner, 'alive');
  applyAction(s, { type: 'broadcastMessage', message: 'Salut' });
  assert.deepEqual(s.messages, ['Salut']);
  const before = JSON.stringify(s);
  assert.match(applyAction(s, { type: 'healPlayer', amount: 1 }), /Soigner/);
  assert.match(applyAction(s, { type: 'damagePlayer', amount: 1 }), /dégât/);
  assert.equal(JSON.stringify(s), before);
});

test('evaluateBlueprint : liste d\'actions appliquée, journal et état initial intact', () => {
  const bp = {
    version: 1,
    name: 'Test',
    nodes: [
      { id: 'start', type: NODE_TYPES.START, label: 'Début' },
      {
        id: 'act',
        type: NODE_TYPES.ACTION,
        label: 'Massacre',
        actions: [
          { type: 'killPlayer', amount: 2, target: 'random' },
          { type: 'addScore', amount: 10, target: 'lastKiller' },
          { type: 'broadcastMessage', message: 'Deux joueurs sont tombés' },
        ],
      },
      conditionNode({ metric: 'score', min: 10, max: null }),
      { id: 'end', type: NODE_TYPES.END, label: 'Fin' },
    ],
    edges: [
      { from: 'start', to: 'act', label: null },
      { from: 'act', to: 'check', label: null },
      { from: 'check', to: 'end', label: EDGE_LABELS.TRUE },
    ],
  };
  const initial = { playersAlive: 5 };
  const result = evaluateBlueprint(bp, initial);
  assert.deepEqual(result.errors, []);
  assert.deepEqual(pathIds(result), ['start', 'act', 'check', 'end']);
  assert.equal(result.finalState.kills, 2);
  assert.equal(result.finalState.playersAlive, 3);
  assert.equal(result.finalState.score, 10);
  assert.deepEqual(result.finalState.messages, ['Deux joueurs sont tombés']);
  assert.deepEqual(initial, { playersAlive: 5 });
  const actLog = result.log.filter((e) => e.nodeId === 'act').map((e) => e.text);
  assert.equal(actLog.length, 3);
  assert.equal(actLog[0], 'Tuer 2 joueur(s) (random)');
  assert.ok(result.log.some((e) => e.nodeId === 'check' && /vrai/.test(e.text)));
  assert.ok(result.log.some((e) => e.nodeId === 'end'));
});

/* ------------------------------------------------------------------ */
/* Graphe par défaut (sans boucle)                                     */
/* ------------------------------------------------------------------ */

test('createDefaultBlueprint : un seul survivant -> vainqueur déclaré', () => {
  const result = evaluateBlueprint(createDefaultBlueprint(), { playersAlive: 1 });
  assert.deepEqual(pathIds(result), ['start', 'condition-1', 'action-win', 'end']);
  assert.equal(result.currentNode.id, 'end');
  assert.equal(result.finalState.winner, 'alive');
  assert.equal(result.finalState.gameState, 'RESULTS');
  assert.doesNotMatch(result.errors.join('\n'), /boucle/i);
  assert.match(result.errors.join('\n'), /action-next/);
});

test('createDefaultBlueprint : plusieurs survivants -> jour suivant', () => {
  const result = evaluateBlueprint(createDefaultBlueprint(), {});
  assert.deepEqual(pathIds(result), ['start', 'condition-1', 'action-next', 'end']);
  assert.equal(result.finalState.days, 2);
  assert.equal(result.finalState.messages.length, 1);
  assert.equal(result.finalState.winner, null);
  assert.match(result.errors.join('\n'), /action-win/);
});

test('MAX_STEPS : constante exposée', () => {
  assert.equal(typeof MAX_STEPS, 'number');
  assert.ok(MAX_STEPS > 0);
});
 