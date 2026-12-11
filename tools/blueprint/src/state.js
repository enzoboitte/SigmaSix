/**
 * Machine à états de partie pour le blueprint.
 *
 * Cycle : MENU -> PLAYING -> ROUND_END -> RESULTS -> (MENU | PLAYING)
 *
 * - MENU      : écran d'accueil, on peut lancer une partie.
 * - PLAYING   : round en cours, le dernier survivant gagne.
 * - ROUND_END : fin du round, on affiche le vainqueur puis on passe aux résultats.
 * - RESULTS   : bilan de partie, retour au menu ou relance d'une partie.
 */

export const STATES = Object.freeze({
  MENU: 'MENU',
  PLAYING: 'PLAYING',
  ROUND_END: 'ROUND_END',
  RESULTS: 'RESULTS',
});

/**
 * Transitions autorisées : chaque état liste ses états suivants possibles.
 */
export const TRANSITIONS = Object.freeze({
  [STATES.MENU]: Object.freeze([STATES.PLAYING]),
  [STATES.PLAYING]: Object.freeze([STATES.ROUND_END]),
  [STATES.ROUND_END]: Object.freeze([STATES.RESULTS]),
  [STATES.RESULTS]: Object.freeze([STATES.MENU, STATES.PLAYING]),
});

/**
 * Libellés des boutons associés à chaque transition (pour l'interface).
 * Clé : `${from}->${to}`.
 */
export const BUTTON_LABELS = Object.freeze({
  'MENU->PLAYING': 'Démarrer la partie',
  'PLAYING->ROUND_END': 'Terminer le round (dernier survivant)',
  'ROUND_END->RESULTS': 'Voir les résultats',
  'RESULTS->MENU': 'Retour au menu',
  'RESULTS->PLAYING': 'Rejouer',
});

/**
 * Renvoie la liste des états suivants autorisés depuis `state`.
 * @param {string} state état courant
 * @returns {string[]} états suivants autorisés (vide si état inconnu)
 */
export function allowedTransitions(state) {
  return TRANSITIONS[state] ? [...TRANSITIONS[state]] : [];
}

/**
 * Renvoie le prochain état autorisé pour un bouton.
 * Si `state` n'a qu'une seule transition, on la renvoie directement.
 * Sinon (ex. RESULTS -> MENU | PLAYING), `target` doit être fourni.
 *
 * @param {string} state état courant
 * @param {string} [target] état cible souhaité (obligatoire si plusieurs choix)
 * @returns {string|null} l'état cible autorisé, ou null si transition invalide
 */
export function nextTransition(state, target) {
  const allowed = allowedTransitions(state);
  if (allowed.length === 0) return null;
  if (target === undefined) return allowed.length === 1 ? allowed[0] : null;
  return allowed.includes(target) ? target : null;
}

/**
 * Vérifie qu'une transition est autorisée.
 * @param {string} from état de départ
 * @param {string} to état d'arrivée
 * @returns {boolean}
 */
export function canTransition(from, to) {
  return allowedTransitions(from).includes(to);
}

/**
 * Machine à états : encapsule l'état courant et applique les transitions.
 */
export class GameStateMachine {
  /**
   * @param {string} [initial=STATES.MENU] état initial
   */
  constructor(initial = STATES.MENU) {
    if (!TRANSITIONS[initial]) {
      throw new Error(`État initial inconnu : ${initial}`);
    }
    this.state = initial;
    this.listeners = new Set();
  }

  /** @returns {string} état courant */
  getState() {
    return this.state;
  }

  /**
   * Tente de passer à `target`.
   * @param {string} target état cible
   * @returns {boolean} true si la transition a été appliquée
   */
  transition(target) {
    if (!canTransition(this.state, target)) return false;
    const from = this.state;
    this.state = target;
    for (const listener of this.listeners) {
      listener(from, target);
    }
    return true;
  }

  /**
   * Abonne un listener aux changements d'état.
   * @param {(from: string, to: string) => void} listener
   * @returns {() => void} fonction de désabonnement
   */
  subscribe(listener) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /**
   * Renvoie les boutons disponibles pour l'état courant :
   * [{ from, to, label }] prêts à être affichés.
   * @returns {{from: string, to: string, label: string}[]}
   */
  getButtons() {
    return allowedTransitions(this.state).map((to) => ({
      from: this.state,
      to,
      label: BUTTON_LABELS[`${this.state}->${to}`] || `${this.state} -> ${to}`,
    }));
  }
}

export default GameStateMachine;