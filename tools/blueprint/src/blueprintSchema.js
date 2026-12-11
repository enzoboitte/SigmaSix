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
 *         metric: kills        # kills | deaths | days | playersAlive
 *         min: 3               # minimum (optionnel)
 *         max: 10              # maximum (optionnel)
 *     - id: act
 *       type: action
 *       label: "Tuer un joueur"
 *       action: killPlayer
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
]);

/** Actions connues pour un nœud de type `action`. */
export const ACTION_TYPES = Object.freeze([
  'killPlayer',
  'eliminatePlayer',
  'advanceDay',
  'healPlayer',
  'giveItem',
]);

/** Bornes du graphe et de ses éléments (utilisées par la normalisation). */
export const LIMITS = Object.freeze({
  nodes: { min: 1, max: 200 },
  edges: { min: 0, max: 500 },
  days: { min: 1, max: 365 },
  kills: { min: 0, max: 64 },
  deaths: { min: 0, max: 64 },
  players: { min: 2, max: 64 },
});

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
      label: 'Condition',
      condition: Object.freeze({ metric: 'kills', min: 1, max: null }),
    }),
    Object.freeze({
      id: 'action-1',
      type: NODE_TYPES.ACTION,
      label: 'Action',
      action: 'killPlayer',
    }),
    Object.freeze({ id: 'end', type: NODE_TYPES.END, label: 'Fin' }),
  ]),
  edges: Object.freeze([
    Object.freeze({ from: 'start', to: 'condition-1' }),
    Object.freeze({ from: 'condition-1', to: 'action-1', label: EDGE_LABELS.TRUE }),
    Object.freeze({ from: 'condition-1', to: 'end', label: EDGE_LABELS.FALSE }),
    Object.freeze({ from: 'action-1', to: 'condition-1' }),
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
    nodes: DEFAULT_BLUEPRINT.nodes.map((node) => ({
      ...node,
      condition: node.condition ? { ...node.condition } : undefined,
    })),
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
 * Normalise un nœud brut (tel que produit par `yaml.parse`) en nœud du
 * schéma : `id`, `type`, `label`, plus `condition`/`action` selon le type.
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
    const min = toOptionalInt(rawCond.min, LIMITS.kills.min, LIMITS.kills.max);
    const max = toOptionalInt(rawCond.max, LIMITS.kills.min, LIMITS.kills.max);
    node.condition = { metric, min, max };
  }

  if (type === NODE_TYPES.ACTION) {
    node.action = toStr(src.action, ACTION_TYPES[0]);
  }

  // Conserve les clés inconnues du nœud (sans les écraser).
  for (const [key, value] of Object.entries(src)) {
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
        for (const bound of ['min', 'max']) {
          const v = cond[bound];
          if (v === undefined || v === null) continue;
          if (typeof v !== 'number' || !Number.isFinite(v)) {
            err(`${where} : « condition.${bound} » invalide : ${JSON.stringify(v)} (nombre attendu).`);
          } else if (v < LIMITS.kills.min || v > LIMITS.kills.max) {
            err(
              `${where} : « condition.${bound} » hors bornes : ${v} ` +
                `(attendu entre ${LIMITS.kills.min} et ${LIMITS.kills.max}).`,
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
    if (node.type === NODE_TYPES.ACTION) {
      if (typeof node.action !== 'string' || node.action.trim() === '') {
        err(`${where} : champ « action » manquant ou invalide (chaîne non vide attendue).`);
      } else if (!ACTION_TYPES.includes(node.action)) {
        err(
          `${where} : action inconnue « ${node.action} » ` +
            `(connues : ${ACTION_TYPES.join(', ')}).`,
        );
      }
    }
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
  LIMITS,
  DEFAULT_BLUEPRINT,
  createDefaultBlueprint,
  normalizeBlueprint,
  validateBlueprint,
  loadBlueprint,
};
