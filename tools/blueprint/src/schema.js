/**
 * Schéma du fichier `round.yml` du blueprint.
 *
 * Structure attendue :
 *   version: 1
 *   name: "Mon round"
 *   players:
 *     - Alice
 *     - Bob
 *   settings:
 *     roundTime: 300          # secondes
 *     winCondition: lastSurvivor
 *     friendlyFire: false
 *     maxPlayers: 16
 *
 * Ce module fournit :
 * - `createDefaultRound()` : un round par défaut prêt à être édité ;
 * - `validateRound(obj)`   : liste d'erreurs (tableau de chaînes, vide si OK) ;
 * - `normalizeRound(obj)`  : normalisation des valeurs chargées (types,
 *   valeurs par défaut, bornes) — renvoie un round propre, sans erreur levée ;
 * - `loadRound(src)`       : normalisation + validation en une passe, avec
 *   `{ round, errors }` pour alimenter l'interface.
 */

/** Version du format de fichier. */
export const SCHEMA_VERSION = 1;

/** Conditions de victoire connues. */
export const WIN_CONDITIONS = Object.freeze(['lastSurvivor']);

/** Bornes des réglages (utilisées par la normalisation et la validation). */
export const LIMITS = Object.freeze({
  roundTime: { min: 10, max: 7200 },
  maxPlayers: { min: 2, max: 64 },
});

/**
 * Round par défaut : sert de modèle à l'interface et à `createDefaultRound()`.
 */
export const DEFAULT_ROUND = Object.freeze({
  version: SCHEMA_VERSION,
  name: 'Nouveau round',
  players: Object.freeze(['Joueur 1', 'Joueur 2']),
  settings: Object.freeze({
    roundTime: 300,
    winCondition: 'lastSurvivor',
    friendlyFire: false,
    maxPlayers: 16,
  }),
});

/**
 * Crée une copie fraîche du round par défaut (mutable, sans partage
 * d'objet avec `DEFAULT_ROUND`).
 *
 * @returns {{version: number, name: string, players: string[], settings: object}}
 */
export function createDefaultRound() {
  return {
    version: DEFAULT_ROUND.version,
    name: DEFAULT_ROUND.name,
    players: [...DEFAULT_ROUND.players],
    settings: { ...DEFAULT_ROUND.settings },
  };
}

/* ------------------------------------------------------------------ */
/* Helpers de normalisation                                            */
/* ------------------------------------------------------------------ */

const isPlainObject = (v) =>
  v !== null && typeof v === 'object' && !Array.isArray(v);

/** Normalise un booléen venant du YAML (ou d'une saisie utilisateur). */
function toBool(v, fallback) {
  if (typeof v === 'boolean') return v;
  if (typeof v === 'string') {
    const s = v.trim().toLowerCase();
    if (['true', 'yes', 'on', 'oui', '1'].includes(s)) return true;
    if (['false', 'no', 'off', 'non', '0'].includes(s)) return false;
  }
  if (typeof v === 'number') return v !== 0;
  return fallback;
}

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

/**
 * Normalise un objet round brut (tel que produit par `yaml.parse`) en un
 * objet au format du schéma : types corrects, valeurs par défaut, bornes.
 * Les clés inconnues sont conservées telles quelles (rétrocompatibilité).
 *
 * @param {unknown} obj objet brut (peut être invalide)
 * @returns {{version: number, name: string, players: string[], settings: object}}
 */
export function normalizeRound(obj) {
  const src = isPlainObject(obj) ? obj : {};
  const rawSettings = isPlainObject(src.settings) ? src.settings : {};

  const players = Array.isArray(src.players)
    ? src.players
        .map((p) => (typeof p === 'string' ? p : String(p ?? '')))
        .map((p) => p.trim())
        .filter((p) => p !== '')
    : [];

  const settings = {
    roundTime: clamp(
      toInt(rawSettings.roundTime, DEFAULT_ROUND.settings.roundTime),
      LIMITS.roundTime.min,
      LIMITS.roundTime.max,
    ),
    winCondition:
      typeof rawSettings.winCondition === 'string' &&
      rawSettings.winCondition.trim() !== ''
        ? rawSettings.winCondition.trim()
        : DEFAULT_ROUND.settings.winCondition,
    friendlyFire: toBool(rawSettings.friendlyFire, DEFAULT_ROUND.settings.friendlyFire),
    maxPlayers: clamp(
      toInt(rawSettings.maxPlayers, DEFAULT_ROUND.settings.maxPlayers),
      LIMITS.maxPlayers.min,
      LIMITS.maxPlayers.max,
    ),
  };

  // Conserve les clés de settings inconnues (sans les écraser).
  for (const [key, value] of Object.entries(rawSettings)) {
    if (!(key in settings)) settings[key] = value;
  }

  const round = {
    version: toInt(src.version, SCHEMA_VERSION),
    name:
      typeof src.name === 'string' && src.name.trim() !== ''
        ? src.name.trim()
        : DEFAULT_ROUND.name,
    players,
    settings,
  };

  // Conserve les clés racine inconnues.
  for (const [key, value] of Object.entries(src)) {
    if (!(key in round)) round[key] = value;
  }

  return round;
}

/* ------------------------------------------------------------------ */
/* Validation                                                          */
/* ------------------------------------------------------------------ */

/**
 * Valide un objet round (déjà normalisé ou brut) et renvoie la liste des
 * erreurs trouvées. Une liste vide signifie que le round est valide.
 *
 * @param {unknown} obj objet à valider
 * @returns {string[]} liste d'erreurs (vide si valide)
 */
export function validateRound(obj) {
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

  // --- players ---
  if (!Array.isArray(obj.players)) {
    err('Champ « players » manquant ou invalide (liste attendue).');
  } else {
    if (obj.players.length < 2) {
      err(`« players » doit contenir au moins 2 joueurs (trouvé : ${obj.players.length}).`);
    }
    const seen = new Set();
    obj.players.forEach((p, i) => {
      if (typeof p !== 'string' || p.trim() === '') {
        err(`Joueur ${i + 1} : nom invalide (chaîne non vide attendue).`);
      } else {
        const key = p.trim().toLowerCase();
        if (seen.has(key)) err(`Joueur en double : « ${p.trim()} ».`);
        seen.add(key);
      }
    });
  }

  // --- settings ---
  if (!isPlainObject(obj.settings)) {
    err('Section « settings » manquante ou invalide (carte attendue).');
    return errors;
  }

  const s = obj.settings;

  if (s.roundTime === undefined || s.roundTime === null) {
    err('Réglage « roundTime » manquant.');
  } else if (typeof s.roundTime !== 'number' || !Number.isFinite(s.roundTime)) {
    err(`Réglage « roundTime » invalide : ${JSON.stringify(s.roundTime)} (nombre attendu).`);
  } else if (s.roundTime < LIMITS.roundTime.min || s.roundTime > LIMITS.roundTime.max) {
    err(
      `Réglage « roundTime » hors bornes : ${s.roundTime} ` +
        `(attendu entre ${LIMITS.roundTime.min} et ${LIMITS.roundTime.max} secondes).`,
    );
  }

  if (s.winCondition === undefined || s.winCondition === null) {
    err('Réglage « winCondition » manquant.');
  } else if (typeof s.winCondition !== 'string') {
    err(`Réglage « winCondition » invalide : ${JSON.stringify(s.winCondition)} (chaîne attendue).`);
  } else if (!WIN_CONDITIONS.includes(s.winCondition)) {
    err(
      `Condition de victoire inconnue : « ${s.winCondition} » ` +
        `(connues : ${WIN_CONDITIONS.join(', ')}).`,
    );
  }

  if (s.friendlyFire !== undefined && typeof s.friendlyFire !== 'boolean') {
    err(`Réglage « friendlyFire » invalide : ${JSON.stringify(s.friendlyFire)} (booléen attendu).`);
  }

  if (s.maxPlayers !== undefined && s.maxPlayers !== null) {
    if (typeof s.maxPlayers !== 'number' || !Number.isFinite(s.maxPlayers)) {
      err(`Réglage « maxPlayers » invalide : ${JSON.stringify(s.maxPlayers)} (nombre attendu).`);
    } else if (s.maxPlayers < LIMITS.maxPlayers.min || s.maxPlayers > LIMITS.maxPlayers.max) {
      err(
        `Réglage « maxPlayers » hors bornes : ${s.maxPlayers} ` +
          `(attendu entre ${LIMITS.maxPlayers.min} et ${LIMITS.maxPlayers.max}).`,
      );
    } else if (Array.isArray(obj.players) && obj.players.length > s.maxPlayers) {
      err(
        `Trop de joueurs : ${obj.players.length} déclarés pour maxPlayers = ${s.maxPlayers}.`,
      );
    }
  }

  return errors;
}

/* ------------------------------------------------------------------ */
/* Chargement en une passe                                             */
/* ------------------------------------------------------------------ */

/**
 * Normalise puis valide un objet round. Pratique pour l'interface :
 * renvoie toujours un round exploitable, même si `errors` n'est pas vide.
 *
 * @param {unknown} obj objet brut (issu du YAML ou de l'éditeur)
 * @returns {{round: object, errors: string[]}}
 */
export function loadRound(obj) {
  const round = normalizeRound(obj);
  const errors = validateRound(round);
  return { round, errors };
}

export default {
  SCHEMA_VERSION,
  WIN_CONDITIONS,
  LIMITS,
  DEFAULT_ROUND,
  createDefaultRound,
  normalizeRound,
  validateRound,
  loadRound,
};