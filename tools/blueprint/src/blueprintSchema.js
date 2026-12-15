/**
 * Schéma du graphe de mini-jeux du blueprint (façon « Blue Prince »).
 *
 * Structure attendue :
 *   version: 1
 *   name: "Mon mini-jeu"
 *   nodes:
 *     - id: start
 *       type: start
 *       label: "Début"
 *     - id: check
 *       type: condition
 *       label: "Assez de joueurs éliminés ?"
 *       condition:
 *         metric: kills        # kills | deaths | days | playersAlive | score | roundTime
 *         min: 3               # minimum (optionnel)
 *         max: 10              # maximum (optionnel)
 *     - id: act
 *       type: action
 *       label: "Tuer un joueur"
 *       actions:               # liste d'actions exécutées dans l'ordre
 *         - type: killPlayer
 *           amount: 1
 *           target: random
 *         - type: broadcastMessage
 *           message: "Un joueur est tombé !"
 *     - id: end
 *       type: end
 *       label: "Fin"
 *   edges:
 *     - from: start
 *       to: check
 *     - from: check
 *       to: act
 *       label: true            # true | false
 *     - from: check
 *       to: end
 *       label: false
 *
 * Chaque nœud est relié à un ou plusieurs autres par des arêtes ; une arête
 * peut porter un libellé (`true`/`false`) qui conditionne le passage : si la
 * condition du nœud source est vérifiée, on suit l'arête `true`, sinon `false`.
 *
 * Ce module fournit :
 * - `createDefaultBlueprint()` : un graphe par défaut prêt à être édité ;
 * - `normalizeBlueprint(obj)`  : normalisation des valeurs chargées (types,
 *   valeurs par défaut, bornes) — renvoie un blueprint propre, sans erreur levée ;
 * - `validateBlueprint(obj)`   : liste d'erreurs (tableau de chaînes, vide si OK) ;
 * - `loadBlueprint(src)`       : normalisation + validation en une passe, avec
 *   `{ blueprint, errors }` pour alimenter l'interface.
 */

/** Version du format de fichier. */
export const SCHEMA_VERSION = 1;

/** Types de nœuds connus du graphe. */
export const NODE_TYPES = Object.freeze({
  START: 'start',
  CONDITION: 'condition',
  ACTION: 'action',
  END: 'end',
});

/** Liste des types de nœuds (pour validation et interface). */
export const NODE_TYPE_LIST = Object.freeze([
  NODE_TYPES.START,
  NODE_TYPES.CONDITION,
  NODE_TYPES.ACTION,
  NODE_TYPES.END,
]);

/** Libellés d'arêtes autorisés (condition vérifiée ou non). */
export const EDGE_LABELS = Object.freeze({
  TRUE: 'true',
  FALSE: 'false',
});

/** Liste des libellés d'arêtes (pour validation et interface). */
export const EDGE_LABEL_LIST = Object.freeze([EDGE_LABELS.TRUE, EDGE_LABELS.FALSE]);

/** Métriques évaluables par un nœud de type `condition`. */
export const CONDITION_METRICS = Object.freeze([
  'kills',
  'deaths',
  'days',
  'playersAlive',
  'score',
  'roundTime',
]);

/** Actions connues pour un nœud de type `action`. */
export const ACTION_TYPES = Object.freeze([
  'killPlayer',
  'eliminatePlayer',
  'revivePlayer',
  'healPlayer',
  'damagePlayer',
  'advanceDay',
  'giveItem',
  'removeItem',
  'addScore',
  'setGameState',
  'declareWinner',
  'wait',
  'broadcastMessage',
]);

/** Cibles possibles d'une action. */
export const TARGETS = Object.freeze(['random', 'all', 'alive', 'dead', 'lastKiller', 'leader']);

/** États de partie acceptés par `setGameState`. */
export const GAME_STATES = Object.freeze(['MENU', 'PLAYING', 'ROUND_END', 'RESULTS']);

/**
 * Paramètres utilisés par chaque type d'action :
 * - `amount`  : entier >= 1 (secondes pour `wait`), défaut 1 ;
 * - `target`  : l'une des `TARGETS`, défaut `random` ;
 * - `item`    : nom d'objet (chaîne non vide) ;
 * - `state`   : l'un des `GAME_STATES` ;
 * - `message` : texte libre.
 */
export const ACTION_PARAMS = Object.freeze({
  killPlayer: Object.freeze(['amount', 'target']),
  eliminatePlayer: Object.freeze(['amount', 'target']),
  revivePlayer: Object.freeze(['amount', 'target']),
  healPlayer: Object.freeze(['amount', 'target']),
  damagePlayer: Object.freeze(['amount', 'target']),
  advanceDay: Object.freeze(['amount']),
  giveItem: Object.freeze(['item', 'amount', 'target']),
  removeItem: Object.freeze(['item', 'amount', 'target']),
  addScore: Object.freeze(['amount', 'target']),
  setGameState: Object.freeze(['state']),
  declareWinner: Object.freeze(['target']),
  wait: Object.freeze(['amount']),
  broadcastMessage: Object.freeze(['message']),
});

/** Valeurs par défaut des paramètres d'action. */
const PARAM_DEFAULTS = Object.freeze({
  amount: 1,
  target: 'random',
  item: 'objet',
  state: 'PLAYING',
  message: '',
});

/** Bornes du graphe et de ses éléments (utilisées par la normalisation). */
export const LIMITS = Object.freeze({
  nodes: { min: 1, max: 200 },
  edges: { min: 0, max: 500 },
  days: { min: 1, max: 365 },
  kills: { min: 0, max: 64 },
  deaths: { min: 0, max: 64 },
  players: { min: 2, max: 64 },
  actions: { min: 1, max: 20 },
  amount: { min: 1, max: 9999 },
  conditionValue: { min: 0, max: 9999 },
});

/**
 * Bornes des valeurs `min`/`max` d'une condition selon la métrique :
 * plage historique (0..64) pour les métriques de joueurs, plage générique
 * (0..9999) pour `score` et `roundTime`.
 */
export function conditionBounds(metric) {
  return metric === 'score' || metric === 'roundTime' ? LIMITS.conditionValue : LIMITS.kills;
}

/**
 * Crée une action fraîche du type donné, avec les valeurs par défaut de ses
 * paramètres (type inconnu -> `killPlayer`).
 *
 * @param {string} type type d'action
 * @returns {{type: string}} action
 */
export function createAction(type = ACTION_TYPES[0]) {
  const t = ACTION_TYPES.includes(type) ? type : ACTION_TYPES[0];
  const action = { type: t };
  for (const param of ACTION_PARAMS[t]) action[param] = PARAM_DEFAULTS[param];
  return action;
}

/**
 * Graphe par défaut : sert de modèle à l'interface et à
 * `createDefaultBlueprint()`.
 */
export const DEFAULT_BLUEPRINT = Object.freeze({
  version: SCHEMA_VERSION,
  name: 'Nouveau mini-jeu',
  nodes: Object.freeze([
    Object.freeze({ id: 'start', type: NODE_TYPES.START, label: 'Début' }),
    Object.freeze({
      id: 'condition-1',
      type: NODE_TYPES.CONDITION,
      label: 'Un seul survivant ?',
      condition: Object.freeze({ metric: 'playersAlive', min: null, max: 1 }),
    }),
    Object.freeze({
      id: 'action-win',
      type: NODE_TYPES.ACTION,
      label: 'Victoire',
      actions: Object.freeze([
        Object.freeze({ type: 'declareWinner', target: 'alive' }),
        Object.freeze({ type: 'setGameState', state: 'RESULTS' }),
      ]),
    }),
    Object.freeze({
      id: 'action-next',
      type: NODE_TYPES.ACTION,
      label: 'Jour suivant',
      actions: Object.freeze([
        Object.freeze({ type: 'advanceDay', amount: 1 }),
        Object.freeze({ type: 'broadcastMessage', message: 'Un nouveau jour se lève…' }),
      ]),
    }),
    Object.freeze({ id: 'end', type: NODE_TYPES.END, label: 'Fin' }),
  ]),
  edges: Object.freeze([
    Object.freeze({ from: 'start', to: 'condition-1' }),
    Object.freeze({ from: 'condition-1', to: 'action-win', label: EDGE_LABELS.TRUE }),
    Object.freeze({ from: 'condition-1', to: 'action-next', label: EDGE_LABELS.FALSE }),
    Object.freeze({ from: 'action-win', to: 'end' }),
    Object.freeze({ from: 'action-next', to: 'end' }),
  ]),
});

/**
 * Crée une copie fraîche du graphe par défaut (mutable, sans partage
 * d'objet avec `DEFAULT_BLUEPRINT`).
 *
 * @returns {{version: number, name: string, nodes: object[], edges: object[]}}
 */
export function createDefaultBlueprint() {
  return {
    version: DEFAULT_BLUEPRINT.version,
    name: DEFAULT_BLUEPRINT.name,
    nodes: DEFAULT_BLUEPRINT.nodes.map((node) => {
      const copy = { ...node };
      if (node.condition) copy.condition = { ...node.condition };
      if (node.actions) copy.actions = node.actions.map((a) => ({ ...a }));
      return copy;
    }),
    edges: DEFAULT_BLUEPRINT.edges.map((edge) => ({ ...edge })),
  };
}

/* ------------------------------------------------------------------ */
/* Helpers de normalisation                                            */
/* ------------------------------------------------------------------ */

const isPlainObject = (v) =>
  v !== null && typeof v === 'object' && !Array.isArray(v);

/** Normalise un entier : nombre, chaîne numérique, sinon valeur par défaut. */
function toInt(v, fallback) {
  if (typeof v === 'number' && Number.isFinite(v)) return Math.trunc(v);
  if (typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v))) {
    return Math.trunc(Number(v));
  }
  return fallback;
}

/** Borne un nombre entre min et max. */
function clamp(n, min, max) {
  return Math.min(max, Math.max(min, n));
}

/** Normalise une chaîne (trim) ou renvoie le repli si vide/invalide. */
function toStr(v, fallback) {
  if (typeof v === 'string' && v.trim() !== '') return v.trim();
  return fallback;
}

/**
 * Normalise un entier optionnel : renvoie l'entier borné, ou `null` si la
 * valeur est absente/invalide (bornes optionnelles d'une condition).
 */
function toOptionalInt(v, min, max) {
  if (v === undefined || v === null || v === '') return null;
  const n = toInt(v, null);
  return n === null ? null : clamp(n, min, max);
}

/**
 * Normalise une action brute : type connu (sinon `killPlayer`), paramètres
 * du type complétés/bornés ; les clés inconnues sont conservées.
 *
 * @param {unknown} raw action brute (objet ou nom de type)
 * @returns {object} action normalisée
 */
function normalizeAction(raw) {
  const src = isPlainObject(raw) ? raw : { type: raw };
  const type = typeof src.type === 'string' ? src.type.trim() : '';
  const action = createAction(type);
  const params = ACTION_PARAMS[action.type];
  if (params.includes('amount')) {
    action.amount = clamp(toInt(src.amount, 1), LIMITS.amount.min, LIMITS.amount.max);
  }
  if (params.includes('target')) {
    action.target = TARGETS.includes(src.target) ? src.target : PARAM_DEFAULTS.target;
  }
  if (params.includes('item')) action.item = toStr(src.item, PARAM_DEFAULTS.item);
  if (params.includes('state')) {
    action.state = GAME_STATES.includes(src.state) ? src.state : PARAM_DEFAULTS.state;
  }
  if (params.includes('message')) {
    action.message = typeof src.message === 'string' ? src.message : PARAM_DEFAULTS.message;
  }
  for (const [key, value] of Object.entries(src)) {
    if (!(key in action) && key !== 'type') action[key] = value;
  }
  return action;
}

/**
 * Normalise un nœud brut (tel que produit par `yaml.parse`) en nœud du
 * schéma : `id`, `type`, `label`, plus `condition`/`actions` selon le type.
 * Les clés inconnues sont conservées telles quelles (rétrocompatibilité).
 *
 * @param {unknown} raw nœud brut
 * @param {number} index position dans la liste (pour l'identifiant de repli)
 * @returns {object} nœud normalisé
 */
function normalizeNode(raw, index) {
  const src = isPlainObject(raw) ? raw : {};
  const type = NODE_TYPE_LIST.includes(src.type) ? src.type : NODE_TYPES.ACTION;

  const node = {
    id: toStr(src.id, `node-${index + 1}`),
    type,
    label: toStr(src.label, ''),
  };

  if (type === NODE_TYPES.CONDITION) {
    const rawCond = isPlainObject(src.condition) ? src.condition : {};
    const metric = CONDITION_METRICS.includes(rawCond.metric)
      ? rawCond.metric
      : CONDITION_METRICS[0];
    const bounds = conditionBounds(metric);
    const min = toOptionalInt(rawCond.min, bounds.min, bounds.max);
    const max = toOptionalInt(rawCond.max, bounds.min, bounds.max);
    node.condition = { metric, min, max };
  }

  if (type === NODE_TYPES.ACTION) {
    let rawActions = [];
    if (Array.isArray(src.actions)) rawActions = src.actions;
    else if (typeof src.action === 'string' && src.action.trim() !== '') {
      rawActions = [src.action.trim()]; // format historique : `action: killPlayer`
    }
    node.actions = rawActions.slice(0, LIMITS.actions.max).map(normalizeAction);
    if (node.actions.length === 0) node.actions.push(createAction(ACTION_TYPES[0]));
  }

  // Conserve les clés inconnues du nœud (sans les écraser) ; la clé
  // historique `action` des nœuds d'action est abandonnée.
  for (const [key, value] of Object.entries(src)) {
    if (type === NODE_TYPES.ACTION && key === 'action') continue;
    if (!(key in node)) node[key] = value;
  }

  return node;
}

/**
 * Normalise une arête brute en arête du schéma : `from`, `to`, `label`.
 * Le libellé est réduit à `true`/`false` (ou `null` s'il est absent).
 *
 * @param {unknown} raw arête brute
 * @returns {{from: string, to: string, label: string|null}} arête normalisée
 */
function normalizeEdge(raw) {
  const src = isPlainObject(raw) ? raw : {};
  const label =
    typeof src.label === 'string' && EDGE_LABEL_LIST.includes(src.label.trim().toLowerCase())
      ? src.label.trim().toLowerCase()
      : null;
  return {
    from: toStr(src.from, ''),
    to: toStr(src.to, ''),
    label,
  };
}

/**
 * Normalise un objet blueprint brut (tel que produit par `yaml.parse`) en
 * objet au format du schéma : types corrects, valeurs par défaut, bornes.
 * Les clés inconnues sont conservées telles quelles (rétrocompatibilité).
 *
 * @param {unknown} obj objet brut (peut être invalide)
 * @returns {{version: number, name: string, nodes: object[], edges: object[]}}
 */
export function normalizeBlueprint(obj) {
  const src = isPlainObject(obj) ? obj : {};

  const rawNodes = Array.isArray(src.nodes) ? src.nodes : [];
  const rawEdges = Array.isArray(src.edges) ? src.edges : [];

  const nodes = rawNodes
    .slice(0, LIMITS.nodes.max)
    .map((node, i) => normalizeNode(node, i));

  const edges = rawEdges
    .slice(0, LIMITS.edges.max)
    .map((edge) => normalizeEdge(edge));

  const blueprint = {
    version: toInt(src.version, SCHEMA_VERSION),
    name: toStr(src.name, DEFAULT_BLUEPRINT.name),
    nodes,
    edges,
  };

  // Conserve les clés racine inconnues.
  for (const [key, value] of Object.entries(src)) {
    if (!(key in blueprint)) blueprint[key] = value;
  }

  return blueprint;
}

/* ------------------------------------------------------------------ */
/* Validation                                                          */
/* ------------------------------------------------------------------ */

/**
 * Valide la liste `actions` d'un nœud d'action.
 *
 * @param {unknown} actions liste à valider
 * @param {string} where préfixe des messages (« Nœud N »)
 * @param {(msg: string) => void} err collecteur d'erreurs
 */
function validateActions(actions, where, err) {
  if (!Array.isArray(actions) || actions.length === 0) {
    err(`${where} : champ « actions » manquant ou vide (liste d'au moins une action attendue).`);
    return;
  }
  if (actions.length > LIMITS.actions.max) {
    err(`${where} : trop d'actions : ${actions.length} (maximum : ${LIMITS.actions.max}).`);
  }
  actions.forEach((action, j) => {
    const at = `${where}, action ${j + 1}`;
    if (!isPlainObject(action)) {
      err(`${at} : carte attendue.`);
      return;
    }
    if (!ACTION_TYPES.includes(action.type)) {
      err(
        `${at} : action inconnue « ${JSON.stringify(action.type)} » ` +
          `(connues : ${ACTION_TYPES.join(', ')}).`,
      );
      return;
    }
    const params = ACTION_PARAMS[action.type];
    if (
      action.amount !== undefined &&
      (!Number.isInteger(action.amount) || action.amount < LIMITS.amount.min)
    ) {
      err(`${at} : « amount » invalide : ${JSON.stringify(action.amount)} (entier positif attendu).`);
    }
    if (action.target !== undefined && !TARGETS.includes(action.target)) {
      err(
        `${at} : cible invalide « ${JSON.stringify(action.target)} » ` +
          `(attendu : ${TARGETS.join(' | ')}).`,
      );
    }
    if (action.type === 'setGameState' && !GAME_STATES.includes(action.state)) {
      err(
        `${at} : état de partie invalide « ${JSON.stringify(action.state)} » ` +
          `(attendu : ${GAME_STATES.join(' | ')}).`,
      );
    }
    if (
      params.includes('item') &&
      (typeof action.item !== 'string' || action.item.trim() === '')
    ) {
      err(`${at} : « item » manquant ou vide (nom d'objet attendu).`);
    }
    if (action.message !== undefined && typeof action.message !== 'string') {
      err(`${at} : « message » invalide (chaîne attendue).`);
    }
  });
}

/**
 * Valide un objet blueprint (déjà normalisé ou brut) et renvoie la liste des
 * erreurs trouvées. Une liste vide signifie que le blueprint est valide.
 *
 * @param {unknown} obj objet à valider
 * @returns {string[]} liste d'erreurs (vide si valide)
 */
export function validateBlueprint(obj) {
  const errors = [];
  const err = (msg) => errors.push(msg);

  if (!isPlainObject(obj)) {
    err('Le fichier doit contenir une carte YAML (clé: valeur) à la racine.');
    return errors;
  }

  // --- version ---
  if (obj.version === undefined || obj.version === null) {
    err('Champ « version » manquant.');
  } else if (typeof obj.version !== 'number' || !Number.isInteger(obj.version)) {
    err(`Champ « version » invalide : ${JSON.stringify(obj.version)} (entier attendu).`);
  } else if (obj.version > SCHEMA_VERSION) {
    err(`Version ${obj.version} non supportée (attendu : ${SCHEMA_VERSION}).`);
  }

  // --- name ---
  if (obj.name === undefined || obj.name === null) {
    err('Champ « name » manquant.');
  } else if (typeof obj.name !== 'string') {
    err(`Champ « name » invalide : ${JSON.stringify(obj.name)} (chaîne attendue).`);
  } else if (obj.name.trim() === '') {
    err('Champ « name » vide.');
  }

  // --- nodes ---
  if (!Array.isArray(obj.nodes)) {
    err('Champ « nodes » manquant ou invalide (liste attendue).');
    return errors;
  }
  if (obj.nodes.length < LIMITS.nodes.min) {
    err(`« nodes » doit contenir au moins ${LIMITS.nodes.min} nœud(s) (trouvé : ${obj.nodes.length}).`);
  }
  if (obj.nodes.length > LIMITS.nodes.max) {
    err(`Trop de nœuds : ${obj.nodes.length} (maximum : ${LIMITS.nodes.max}).`);
  }

  const ids = new Set();
  obj.nodes.forEach((node, i) => {
    const where = `Nœud ${i + 1}`;
    if (!isPlainObject(node)) {
      err(`${where} : carte attendue.`);
      return;
    }
    if (typeof node.id !== 'string' || node.id.trim() === '') {
      err(`${where} : « id » manquant ou invalide (chaîne non vide attendue).`);
    } else if (ids.has(node.id)) {
      err(`${where} : identifiant en double « ${node.id} ».`);
    } else {
      ids.add(node.id);
    }
    if (!NODE_TYPE_LIST.includes(node.type)) {
      err(
        `${where} : type inconnu « ${JSON.stringify(node.type)} » ` +
          `(connus : ${NODE_TYPE_LIST.join(', ')}).`,
      );
    }
    if (node.type === NODE_TYPES.CONDITION) {
      const cond = node.condition;
      if (!isPlainObject(cond)) {
        err(`${where} : section « condition » manquante ou invalide.`);
      } else {
        if (!CONDITION_METRICS.includes(cond.metric)) {
          err(
            `${where} : métrique inconnue « ${JSON.stringify(cond.metric)} » ` +
              `(connues : ${CONDITION_METRICS.join(', ')}).`,
          );
        }
        const bounds = conditionBounds(cond.metric);
        for (const bound of ['min', 'max']) {
          const v = cond[bound];
          if (v === undefined || v === null) continue;
          if (typeof v !== 'number' || !Number.isFinite(v)) {
            err(`${where} : « condition.${bound} » invalide : ${JSON.stringify(v)} (nombre attendu).`);
          } else if (v < bounds.min || v > bounds.max) {
            err(
              `${where} : « condition.${bound} » hors bornes : ${v} ` +
                `(attendu entre ${bounds.min} et ${bounds.max}).`,
            );
          }
        }
        if (
          typeof cond.min === 'number' &&
          typeof cond.max === 'number' &&
          cond.min > cond.max
        ) {
          err(`${where} : « condition.min » (${cond.min}) supérieur à « condition.max » (${cond.max}).`);
        }
      }
    }
    if (node.type === NODE_TYPES.ACTION) validateActions(node.actions, where, err);
  });

  // --- edges ---
  if (!Array.isArray(obj.edges)) {
    err('Champ « edges » manquant ou invalide (liste attendue).');
    return errors;
  }
  if (obj.edges.length > LIMITS.edges.max) {
    err(`Trop d'arêtes : ${obj.edges.length} (maximum : ${LIMITS.edges.max}).`);
  }

  obj.edges.forEach((edge, i) => {
    const where = `Arête ${i + 1}`;
    if (!isPlainObject(edge)) {
      err(`${where} : carte attendue.`);
      return;
    }
    if (typeof edge.from !== 'string' || edge.from.trim() === '') {
      err(`${where} : « from » manquant ou invalide (chaîne non vide attendue).`);
    } else if (!ids.has(edge.from)) {
      err(`${where} : nœud source inconnu « ${edge.from} ».`);
    }
    if (typeof edge.to !== 'string' || edge.to.trim() === '') {
      err(`${where} : « to » manquant ou invalide (chaîne non vide attendue).`);
    } else if (!ids.has(edge.to)) {
      err(`${where} : nœud cible inconnu « ${edge.to} ».`);
    }
    if (edge.from === edge.to) {
      err(`${where} : une arête ne peut pas boucler sur le même nœud (« ${edge.from} »).`);
    }
    if (edge.label !== undefined && edge.label !== null) {
      if (typeof edge.label !== 'string' || !EDGE_LABEL_LIST.includes(edge.label)) {
        err(
          `${where} : libellé invalide « ${JSON.stringify(edge.label)} » ` +
            `(attendu : ${EDGE_LABEL_LIST.join(' | ')}).`,
        );
      }
    }
  });

  // --- cohérence du graphe ---
  const starts = obj.nodes.filter((n) => isPlainObject(n) && n.type === NODE_TYPES.START);
  if (starts.length === 0) {
    err('Aucun nœud de type « start » : le graphe n’a pas de point d’entrée.');
  }
  const ends = obj.nodes.filter((n) => isPlainObject(n) && n.type === NODE_TYPES.END);
  if (ends.length === 0) {
    err('Aucun nœud de type « end » : le graphe n’a pas de point de sortie.');
  }

  return errors;
}

/* ------------------------------------------------------------------ */
/* Chargement en une passe                                             */
/* ------------------------------------------------------------------ */

/**
 * Normalise puis valide un objet blueprint. Pratique pour l'interface :
 * renvoie toujours un blueprint exploitable, même si `errors` n'est pas vide.
 *
 * @param {unknown} obj objet brut (issu du YAML ou de l'éditeur)
 * @returns {{blueprint: object, errors: string[]}}
 */
export function loadBlueprint(obj) {
  const blueprint = normalizeBlueprint(obj);
  const errors = validateBlueprint(blueprint);
  return { blueprint, errors };
}

export default {
  SCHEMA_VERSION,
  NODE_TYPES,
  NODE_TYPE_LIST,
  EDGE_LABELS,
  EDGE_LABEL_LIST,
  CONDITION_METRICS,
  ACTION_TYPES,
  ACTION_PARAMS,
  TARGETS,
  GAME_STATES,
  LIMITS,
  DEFAULT_BLUEPRINT,
  conditionBounds,
  createAction,
  createDefaultBlueprint,
  normalizeBlueprint,
  validateBlueprint,
  loadBlueprint,
};
