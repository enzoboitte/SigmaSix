/**
 * Moteur d'évaluation du graphe de mini-jeux (façon « Blue Prince »).
 *
 * Le graphe est parcouru à partir du nœud `start` : à chaque nœud de type
 * `condition`, la condition est évaluée contre l'état de partie et l'on suit
 * l'arête libellée `true` (condition vérifiée) ou `false` (sinon). Les nœuds
 * `action` sont traversés sans condition, les nœuds `end` terminent le
 * parcours.
 *
 * Exemple d'état de partie :
 *   { kills: 3, deaths: 1, days: 2, playersAlive: 5 }
 *
 * Ce module fournit :
 * - `evaluateCondition(node, gameState)` : évalue la condition d'un nœud
 *   (`true`/`false`), avec les bornes `min`/`max` optionnelles ;
 * - `evaluateBlueprint(blueprint, gameState)` : suit les arêtes depuis le
 *   nœud `start`, détecte les boucles et les nœuds inatteignables, et renvoie
 *   `{ path, currentNode, errors }`.
 */

import { NODE_TYPES, EDGE_LABELS } from './blueprintSchema.js';

/** Nombre maximum de pas de parcours avant arrêt de sécurité. */
export const MAX_STEPS = 10000;

/**
 * Évalue la condition d'un nœud contre l'état de partie.
 *
 * - nœud `condition` : compare la métrique (`kills`, `deaths`, `days`,
 *   `playersAlive`) aux bornes `min`/`max` (optionnelles) ;
 * - tout autre type de nœud : la condition est considérée vérifiée (`true`).
 *
 * Une métrique absente de l'état de partie vaut `0`.
 *
 * @param {object} node nœud du graphe (normalisé)
 * @param {object} [gameState] état de partie : { kills, deaths, days, playersAlive }
 * @returns {boolean} true si la condition est vérifiée
 */
export function evaluateCondition(node, gameState = {}) {
  if (!node || typeof node !== 'object') return false;
  if (node.type !== NODE_TYPES.CONDITION) return true;

  const cond = node.condition;
  if (!cond || typeof cond !== 'object') return false;

  const metric = cond.metric;
  if (typeof metric !== 'string' || metric === '') return false;

  const raw = gameState[metric];
  const value = typeof raw === 'number' && Number.isFinite(raw) ? raw : 0;

  if (typeof cond.min === 'number' && value < cond.min) return false;
  if (typeof cond.max === 'number' && value > cond.max) return false;
  return true;
}

/**
 * Suit les arêtes du graphe depuis le nœud `start` en fonction de l'état de
 * partie, et renvoie le parcours complet.
 *
 * Règles :
 * - le parcours démarre au nœud `start` ;
 * - un nœud `condition` oriente le choix vers l'arête `true` ou `false` ;
 * - un nœud `action` (ou `start`) traverse ses arêtes non libellées ;
 * - un nœud `end` termine le parcours ;
 * - une boucle (nœud déjà visité) arrête le parcours avec une erreur ;
 * - les nœuds jamais atteints depuis `start` sont signalés comme
 *   inatteignables.
 *
 * @param {object} blueprint graphe normalisé ({ nodes, edges })
 * @param {object} [gameState] état de partie : { kills, deaths, days, playersAlive }
 * @returns {{path: object[], currentNode: object|null, errors: string[]}}
 *   `path` : liste des nœuds visités (dans l'ordre) ;
 *   `currentNode` : nœud où le parcours s'est arrêté (`null` si le graphe est vide) ;
 *   `errors` : erreurs rencontrées (boucle, nœud inatteignable, etc.).
 */
export function evaluateBlueprint(blueprint, gameState = {}) {
  const errors = [];
  const err = (msg) => errors.push(msg);

  const nodes = Array.isArray(blueprint?.nodes) ? blueprint.nodes : [];
  const edges = Array.isArray(blueprint?.edges) ? blueprint.edges : [];

  // Index des nœuds par identifiant.
  const byId = new Map();
  for (const node of nodes) {
    if (node && typeof node.id === 'string' && node.id !== '') {
      byId.set(node.id, node);
    }
  }

  // Arêtes sortantes par nœud source.
  const outgoing = new Map();
  for (const edge of edges) {
    if (!edge || typeof edge.from !== 'string') continue;
    if (!outgoing.has(edge.from)) outgoing.set(edge.from, []);
    outgoing.get(edge.from).push(edge);
  }

  // --- point d'entrée ---
  const startNode = nodes.find((n) => n && n.type === NODE_TYPES.START);
  if (!startNode) {
    err('Aucun nœud de type « start » : le parcours ne peut pas démarrer.');
    return { path: [], currentNode: null, errors };
  }

  // --- parcours ---
  const path = [];
  const visited = new Set();
  let current = startNode;
  let steps = 0;

  while (current) {
    if (steps >= MAX_STEPS) {
      err(`Parcours interrompu : plus de ${MAX_STEPS} étapes (boucle probable).`);
      break;
    }
    steps += 1;

    if (visited.has(current.id)) {
      err(`Boucle détectée : le nœud « ${current.id} » a déjà été visité.`);
      break;
    }
    visited.add(current.id);
    path.push(current);

    // Un nœud « end » termine le parcours.
    if (current.type === NODE_TYPES.END) break;

    // Choix de l'arête : condition vérifiée -> « true », sinon « false ».
    const result = evaluateCondition(current, gameState);
    const wanted = result ? EDGE_LABELS.TRUE : EDGE_LABELS.FALSE;

    const candidates = outgoing.get(current.id) || [];
    let nextEdge = null;
    if (candidates.length > 0) {
      // On privilégie l'arête correspondant au résultat de la condition.
      nextEdge = candidates.find((e) => e.label === wanted) || null;
      // À défaut d'arête libellée, on suit la première arête non libellée.
      if (!nextEdge) nextEdge = candidates.find((e) => e.label == null) || null;
    }

    if (!nextEdge) {
      // Nœud sans issue : fin du parcours (erreur si ce n'est pas un « end »).
      if (current.type !== NODE_TYPES.END) {
        err(
          `Le nœud « ${current.id} » n'a aucune arête sortante ` +
            `(parcours interrompu avant la fin).`,
        );
      }
      break;
    }

    const nextNode = byId.get(nextEdge.to);
    if (!nextNode) {
      err(`Arête cassée : le nœud cible « ${nextEdge.to} » est introuvable.`);
      break;
    }
    current = nextNode;
  }

  // --- nœuds inatteignables ---
  const unreachable = nodes.filter(
    (n) => n && typeof n.id === 'string' && n.id !== '' && !visited.has(n.id),
  );
  if (unreachable.length > 0) {
    const ids = unreachable.map((n) => n.id).join(', ');
    err(`Nœud(s) inatteignable(s) depuis « start » : ${ids}.`);
  }

  return { path, currentNode: current ?? null, errors };
}

export default {
  MAX_STEPS,
  evaluateCondition,
  evaluateBlueprint,
};