/**
 * Moteur d'évaluation du graphe de mini-jeux (façon « Blue Prince »).
 *
 * Le graphe est parcouru à partir du nœud `start` en simulant la partie :
 * - un nœud `condition` évalue sa condition contre l'état simulé courant et
 *   suit l'arête `true` ou `false` ;
 * - un nœud `action` applique sa liste d'actions (`actions: [{type, amount,
 *   target, item, state, message}]`) à une copie de l'état, puis suit son
 *   arête sortante ;
 * - un nœud `end` termine le parcours.
 *
 * Une boucle est autorisée tant que l'état change (bornée par `MAX_STEPS`) ;
 * revenir sur un nœud avec un état identique est une boucle infinie.
 *
 * Ce module fournit :
 * - `createInitialState(gameState)` : état de départ complété ;
 * - `applyAction(state, action)` : applique une action, renvoie le texte du journal ;
 * - `evaluateCondition(node, gameState)` ;
 * - `evaluateBlueprint(blueprint, gameState)` -> `{ path, currentNode,
 *   errors, finalState, log }`.
 */

import { NODE_TYPES, EDGE_LABELS } from './blueprintSchema.js';

/** Nombre maximum de pas de parcours avant arrêt de sécurité. */
export const MAX_STEPS = 1000;

/**
 * Évalue la condition d'un nœud contre l'état de partie.
 *
 * - nœud `condition` : compare la métrique (`kills`, `deaths`, `days`,
 *   `playersAlive`, `score`, `roundTime`) aux bornes `min`/`max` (optionnelles) ;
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

  if (metric === 'killsEvery') return gameState.kills > 0 && gameState.kills % cond.every === 0;
  const raw = gameState[metric];
  const value = typeof raw === 'number' && Number.isFinite(raw) ? raw : 0;

  if (typeof cond.min === 'number' && value < cond.min) return false;
  if (typeof cond.max === 'number' && value > cond.max) return false;
  return true;
}

/** État de partie par défaut au début de la simulation. */
export const DEFAULT_STATE = Object.freeze({
  days: 1,
  kills: 0,
  deaths: 0,
  playersAlive: 8,
  score: 0,
  roundTime: 0,
  gameState: 'PLAYING',
  winner: null,
});

const NUMERIC_FIELDS = ['days', 'kills', 'deaths', 'playersAlive', 'score', 'roundTime'];

/**
 * Construit l'état initial : valeurs par défaut écrasées par les champs
 * valides de `gameState`. Renvoie toujours un nouvel objet.
 */
export function createInitialState(gameState = {}) {
  const src = gameState && typeof gameState === 'object' ? gameState : {};
  const state = { ...DEFAULT_STATE, items: {}, messages: [] };
  for (const key of NUMERIC_FIELDS) {
    if (typeof src[key] === 'number' && Number.isFinite(src[key])) state[key] = src[key];
  }
  if (typeof src.gameState === 'string' && src.gameState !== '') state.gameState = src.gameState;
  if (typeof src.winner === 'string') state.winner = src.winner;
  if (src.items && typeof src.items === 'object' && !Array.isArray(src.items)) {
    for (const [k, v] of Object.entries(src.items)) {
      if (typeof v === 'number' && Number.isFinite(v) && v > 0) state.items[k] = v;
    }
  }
  if (Array.isArray(src.messages)) state.messages = src.messages.map(String);
  return state;
}

function cloneState(state) {
  return { ...state, items: { ...state.items }, messages: [...state.messages] };
}

/** Actions d'un nœud (accepte l'ancien format `action: 'killPlayer'`). */
function nodeActions(node) {
  if (Array.isArray(node.actions)) return node.actions.filter((a) => a && typeof a === 'object');
  if (typeof node.action === 'string' && node.action !== '') return [{ type: node.action }];
  return [];
}

/**
 * Applique une action à l'état (modifié en place) et renvoie la phrase du
 * journal décrivant l'action.
 */
export function applyAction(state, action) {
  const type = action?.type;
  const n = Number.isInteger(action?.amount) && action.amount > 0 ? action.amount : 1;
  const target = typeof action?.target === 'string' && action.target ? action.target : 'random';
  const item = typeof action?.item === 'string' && action.item ? action.item : 'objet';
  const floor = (v) => Math.max(0, v);

  switch (type) {
    case 'killPlayer':
      state.kills += n;
      state.deaths += n;
      state.playersAlive = floor(state.playersAlive - n);
      return `Tuer ${n} joueur(s) (${target})`;
    case 'eliminatePlayer':
      state.deaths += n;
      state.playersAlive = floor(state.playersAlive - n);
      return `Éliminer ${n} joueur(s) (${target})`;
    case 'revivePlayer':
      state.playersAlive += n;
      state.deaths = floor(state.deaths - n);
      return `Réanimer ${n} joueur(s) (${target})`;
    case 'healPlayer':
      return `Soigner de ${n} PV (${target})`;
    case 'damagePlayer':
      return `Infliger ${n} dégât(s) (${target})`;
    case 'advanceDay':
      state.days += n;
      return `Avancer de ${n} jour(s) (jour ${state.days})`;
    case 'giveItem':
      state.items[item] = (state.items[item] || 0) + n;
      return `Donner ${n} × ${item} (${target})`;
    case 'removeItem': {
      const left = floor((state.items[item] || 0) - n);
      if (left > 0) state.items[item] = left;
      else delete state.items[item];
      return `Retirer ${n} × ${item} (${target})`;
    }
    case 'addScore':
      state.score += n;
      return `Ajouter ${n} point(s) (${target}, score ${state.score})`;
    case 'setGameState': {
      const st = typeof action.state === 'string' && action.state ? action.state : state.gameState;
      state.gameState = st;
      return `Passer l'état de partie à ${st}`;
    }
    case 'declareWinner':
      state.winner = target;
      return `Déclarer le vainqueur : ${target}`;
    case 'wait':
      state.roundTime += n;
      return `Attendre ${n} s (temps ${state.roundTime} s)`;
    case 'broadcastMessage': {
      const msg = typeof action.message === 'string' ? action.message : '';
      state.messages.push(msg);
      return `Message : « ${msg} »`;
    }
    default:
      return `Action inconnue « ${String(type)} » ignorée`;
  }
}

/**
 * Simule la partie en suivant les arêtes du graphe depuis le nœud `start`.
 *
 * - un nœud `condition` oriente vers l'arête `true` ou `false` selon l'état simulé ;
 * - un nœud `action` applique ses actions à l'état puis suit son arête ;
 * - un nœud `end` termine le parcours ;
 * - revisiter un nœud avec un état identique = boucle infinie (erreur) ;
 *   une boucle qui modifie l'état est autorisée, bornée par `MAX_STEPS` ;
 * - les nœuds jamais atteints sont signalés inatteignables.
 *
 * @param {object} blueprint graphe ({ nodes, edges })
 * @param {object} [gameState] état initial (écrase `DEFAULT_STATE`)
 * @returns {{path: object[], currentNode: object|null, errors: string[],
 *   finalState: object, log: {nodeId: string, text: string}[]}}
 */
export function evaluateBlueprint(blueprint, gameState = {}) {
  const errors = [];
  const log = [];
  const err = (msg) => errors.push(msg);
  let state = createInitialState(gameState);

  const nodes = Array.isArray(blueprint?.nodes) ? blueprint.nodes : [];
  const edges = Array.isArray(blueprint?.edges) ? blueprint.edges : [];

  const byId = new Map();
  for (const node of nodes) {
    if (node && typeof node.id === 'string' && node.id !== '') byId.set(node.id, node);
  }

  const outgoing = new Map();
  for (const edge of edges) {
    if (!edge || typeof edge.from !== 'string') continue;
    if (!outgoing.has(edge.from)) outgoing.set(edge.from, []);
    outgoing.get(edge.from).push(edge);
  }

  const startNode = nodes.find((n) => n && n.type === NODE_TYPES.START);
  if (!startNode) {
    err('Aucun nœud de type « start » : le parcours ne peut pas démarrer.');
    return { path: [], currentNode: null, errors, finalState: state, log };
  }

  const path = [];
  const visited = new Set();
  const seen = new Set();
  let current = startNode;
  let steps = 0;

  while (current) {
    if (steps >= MAX_STEPS) {
      err(`Parcours interrompu : plus de ${MAX_STEPS} étapes (boucle trop longue).`);
      break;
    }
    steps += 1;

    const key = `${current.id}\u0000${JSON.stringify(state)}`;
    if (seen.has(key)) {
      err(
        `Boucle infinie détectée : le nœud « ${current.id} » est revisité ` +
          `avec un état identique.`,
      );
      log.push({ nodeId: current.id, text: `Boucle infinie sur « ${current.id} »` });
      break;
    }
    seen.add(key);
    visited.add(current.id);
    path.push(current);

    const label = current.label ? ` « ${current.label} »` : '';
    if (current.type === NODE_TYPES.END) {
      log.push({ nodeId: current.id, text: `Fin${label}` });
      break;
    }

    let result = true;
    if (current.type === NODE_TYPES.START) {
      log.push({ nodeId: current.id, text: `Début${label}` });
    } else if (current.type === NODE_TYPES.CONDITION) {
      result = evaluateCondition(current, state);
      const metric = current.condition?.metric ?? '?';
      const value = state[metric];
      log.push({
        nodeId: current.id,
        text: `Condition${label} : ${metric} = ${value ?? 0} -> ${result ? 'vrai' : 'faux'}`,
      });
    } else if (current.type === NODE_TYPES.ACTION) {
      const next = cloneState(state);
      for (const action of nodeActions(current)) {
        log.push({ nodeId: current.id, text: applyAction(next, action) });
      }
      state = next;
    }

    const wanted = result ? EDGE_LABELS.TRUE : EDGE_LABELS.FALSE;
    const candidates = outgoing.get(current.id) || [];
    let nextEdge = candidates.find((e) => e.label === wanted) || null;
    if (!nextEdge) nextEdge = candidates.find((e) => e.label == null) || null;

    if (!nextEdge) {
      err(
        `Le nœud « ${current.id} » n'a aucune arête sortante ` +
          `(parcours interrompu avant la fin).`,
      );
      break;
    }

    const nextNode = byId.get(nextEdge.to);
    if (!nextNode) {
      err(`Arête cassée : le nœud cible « ${nextEdge.to} » est introuvable.`);
      break;
    }
    current = nextNode;
  }

  const unreachable = nodes.filter(
    (n) => n && typeof n.id === 'string' && n.id !== '' && !visited.has(n.id),
  );
  if (unreachable.length > 0) {
    const ids = unreachable.map((n) => n.id).join(', ');
    err(`Nœud(s) inatteignable(s) depuis « start » : ${ids}.`);
  }

  return { path, currentNode: current ?? null, errors, finalState: state, log };
}

export default {
  MAX_STEPS,
  DEFAULT_STATE,
  createInitialState,
  applyAction,
  evaluateCondition,
  evaluateBlueprint,
};