import React from 'react';
import { STATES, BUTTON_LABELS, allowedTransitions } from '../state.js';

/**
 * Ordre linéaire des 4 états de partie, pour l'affichage du fil d'état.
 */
const STATE_ORDER = Object.freeze([
  STATES.MENU,
  STATES.PLAYING,
  STATES.ROUND_END,
  STATES.RESULTS,
]);

/** Libellés affichés pour chaque état. */
const STATE_LABELS = Object.freeze({
  [STATES.MENU]: 'Menu',
  [STATES.PLAYING]: 'Jeu',
  [STATES.ROUND_END]: 'Fin de Round',
  [STATES.RESULTS]: 'Résultat',
});

/** Suffixe de classe CSS de badge par état (voir styles.css). */
const BADGE_CLASS = Object.freeze({
  [STATES.MENU]: 'badge-menu',
  [STATES.PLAYING]: 'badge-playing',
  [STATES.ROUND_END]: 'badge-round-end',
  [STATES.RESULTS]: 'badge-results',
});

/**
 * Affichage linéaire des 4 états de partie (Menu -> Jeu -> Fin de Round ->
 * Résultat) avec l'état courant mis en évidence, et le bouton de transition
 * vers l'état suivant.
 *
 * @param {object} props
 * @param {string} props.current état courant (une des valeurs de STATES)
 * @param {(target: string) => void} props.onTransition appelé quand une transition est déclenchée
 * @returns {JSX.Element}
 */
export default function StateFlow({ current, onTransition }) {
  const currentIndex = STATE_ORDER.indexOf(current);
  const next = allowedTransitions(current);

  // Bouton(s) de transition : un seul si l'état n'a qu'une sortie,
  // sinon un bouton par transition autorisée (ex. RESULTS -> MENU | PLAYING).
  const buttons = next.map((target) => ({
    target,
    label: BUTTON_LABELS[`${current}->${target}`] || `Aller à ${STATE_LABELS[target] || target}`,
  }));

  return (
    <section className="card" aria-label="État de la partie">
      <div className="card-header">
        <h2>État de la partie</h2>
        <span className={`badge ${BADGE_CLASS[current] || 'badge-neutral'}`}>
          {STATE_LABELS[current] || current}
        </span>
      </div>

      <div className="card-body">
        {/* Fil d'état linéaire */}
        <ol className="state-steps" aria-label="Progression des états">
          {STATE_ORDER.map((state, index) => {
            const isCurrent = state === current;
            const isPast = currentIndex !== -1 && index < currentIndex;
            return (
              <React.Fragment key={state}>
                {index > 0 && (
                  <li className="state-step-separator" aria-hidden="true">
                    →
                  </li>
                )}
                <li
                  className={`state-step${isCurrent ? ' is-active' : ''}`}
                  aria-current={isCurrent ? 'step' : undefined}
                >
                  {STATE_LABELS[state]}
                  {isPast && <span className="sr-only"> (terminé)</span>}
                </li>
              </React.Fragment>
            );
          })}
        </ol>

        {/* Boutons de transition vers l'état (ou les états) suivant(s) */}
        <div className="btn-row">
          {buttons.length === 0 ? (
            <p className="message message-empty">Aucune transition disponible.</p>
          ) : (
            buttons.map(({ target, label }) => (
              <button
                key={target}
                type="button"
                className={`btn ${target === next[0] ? 'btn-primary' : ''}`}
                onClick={() => onTransition(target)}
              >
                {label}
              </button>
            ))
          )}
        </div>
      </div>
    </section>
  );
}