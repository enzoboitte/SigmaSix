/**
 * Panneau « Nœud » du blueprint — édition d'un nœud du graphe de mini-jeux.
 *
 * Rôle :
 * - afficher et éditer le type du nœud (start / condition / action / end) ;
 * - afficher et éditer son libellé ;
 * - afficher les champs propres au type :
 *   - `condition` : métrique + nombre de jours min/max (metric « days »)
 *     ou cible/kills min/max (metric « kills ») ;
 *   - `action`    : action libre (texte) ;
 * - notifier chaque modification via `onChange(patch)` où `patch` est un
 *   objet partiel `{ type?, label?, condition?, action? }` fusionné par
 *   l'appelant avec le nœud courant.
 *
 * Le panneau est contrôlé : il reçoit le nœud (`node`) et ne conserve aucun
 * état interne. Les valeurs numériques sont émises au fil de la frappe
 * (chaîne vide => `null`, sinon entier borné) ; l'appelant peut re-normaliser
 * via `normalizeBlueprint` du schéma.
 */

import { useMemo } from 'react';
import {
  NODE_TYPES,
  NODE_TYPE_LIST,
  CONDITION_METRICS,
  ACTION_TYPES,
  LIMITS,
} from '../blueprintSchema.js';

/** Libellés français des types de nœuds. */
export const NODE_TYPE_LABELS = Object.freeze({
  [NODE_TYPES.START]: 'Début',
  [NODE_TYPES.CONDITION]: 'Condition',
  [NODE_TYPES.ACTION]: 'Action',
  [NODE_TYPES.END]: 'Fin',
});

/** Libellés français des métriques de condition. */
export const METRIC_LABELS = Object.freeze({
  kills: 'Joueurs tués (kills)',
  deaths: 'Morts (deaths)',
  days: 'Jours (days)',
  playersAlive: 'Joueurs vivants (playersAlive)',
});

/** Libellés français des actions connues. */
export const ACTION_LABELS = Object.freeze({
  killPlayer: 'Tuer un joueur',
  eliminatePlayer: 'Éliminer un joueur',
  advanceDay: 'Avancer d’un jour',
  healPlayer: 'Soigner un joueur',
  giveItem: 'Donner un objet',
});

/** Bornes numériques des champs min/max selon la métrique. */
const BOUNDS = Object.freeze({
  kills: LIMITS.kills,
  deaths: LIMITS.deaths,
  days: LIMITS.days,
  playersAlive: LIMITS.players,
});

/**
 * Libellés des champs min/max selon la métrique : « jours » pour `days`,
 * « cible/kills » pour les métriques de tués/morts, « joueurs » sinon.
 *
 * @param {string} metric métrique de la condition
 * @returns {{min: string, max: string}} libellés des deux bornes
 */
export function boundLabels(metric) {
  if (metric === 'days') {
    return { min: 'Jours min', max: 'Jours max' };
  }
  if (metric === 'kills' || metric === 'deaths') {
    return { min: 'Kills min', max: 'Kills max' };
  }
  return { min: 'Joueurs min', max: 'Joueurs max' };
}

/**
 * Normalise une valeur de champ numérique : chaîne vide => `null`,
 * sinon entier borné entre `min` et `max`.
 *
 * @param {string|number|null|undefined} value valeur saisie
 * @param {number} min borne basse
 * @param {number} max borne haute
 * @returns {number|null} entier borné ou `null`
 */
function toBoundedInt(value, min, max) {
  if (value === '' || value === null || value === undefined) return null;
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return Math.min(max, Math.max(min, Math.trunc(n)));
}

/**
 * Saisie numérique bornée : conserve la chaîne saisie tant qu'elle est
 * éditable, émet un entier borné (ou `null`) via `onValue`.
 *
 * @param {object} props
 * @param {string} props.id identifiant du champ (label `htmlFor`)
 * @param {string} props.label libellé du champ
 * @param {string|number|null|undefined} props.value valeur courante
 * @param {number} props.min borne basse
 * @param {number} props.max borne haute
 * @param {(value: number|null) => void} props.onValue appel à chaque frappe
 * @param {boolean} [props.disabled] champ désactivé
 * @returns {JSX.Element}
 */
function NumberField({ id, label, value, min, max, onValue, disabled = false }) {
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <input
        id={id}
        className="input"
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        step={1}
        value={value === null || value === undefined ? '' : value}
        placeholder="—"
        onChange={(e) => onValue(toBoundedInt(e.target.value, min, max))}
        disabled={disabled}
      />
    </div>
  );
}

/**
 * Panneau d'édition d'un nœud du graphe.
 *
 * @param {object} props
 * @param {object|null} props.node nœud à éditer (`null` => message vide)
 * @param {(patch: object) => void} [props.onChange] appelé à chaque
 *   modification avec un patch partiel `{ type?, label?, condition?, action? }`
 * @param {boolean} [props.disabled] désactive tous les champs
 * @returns {JSX.Element}
 */
export default function NodeEditor({ node, onChange, disabled = false }) {
  const metric = node?.condition?.metric ?? CONDITION_METRICS[0];
  const bounds = BOUNDS[metric] ?? LIMITS.kills;
  const labels = useMemo(() => boundLabels(metric), [metric]);

  /** Émet un patch partiel vers l'appelant. */
  const emit = (patch) => {
    if (typeof onChange === 'function') onChange(patch);
  };

  if (!node) {
    return (
      <section className="card node-editor" aria-label="Édition du nœud">
        <div className="card-header">
          <h2>Nœud</h2>
        </div>
        <div className="card-body">
          <p className="message-empty">Aucun nœud sélectionné.</p>
        </div>
      </section>
    );
  }

  const type = NODE_TYPE_LIST.includes(node.type) ? node.type : NODE_TYPES.ACTION;

  /** Changement de type : repart d'une condition/action par défaut. */
  const handleTypeChange = (event) => {
    const nextType = event.target.value;
    if (!NODE_TYPE_LIST.includes(nextType)) return;
    const patch = { type: nextType };
    if (nextType === NODE_TYPES.CONDITION && !node.condition) {
      patch.condition = { metric: CONDITION_METRICS[0], min: null, max: null };
    }
    if (nextType === NODE_TYPES.ACTION && !node.action) {
      patch.action = ACTION_TYPES[0];
    }
    emit(patch);
  };

  /** Changement de métrique : réinitialise les bornes au nouveau domaine. */
  const handleMetricChange = (event) => {
    const nextMetric = event.target.value;
    if (!CONDITION_METRICS.includes(nextMetric)) return;
    emit({
      condition: {
        metric: nextMetric,
        min: null,
        max: null,
      },
    });
  };

  /** Mise à jour d'une borne (min/max) de la condition. */
  const handleBoundChange = (bound) => (value) => {
    emit({
      condition: {
        metric,
        min: bound === 'min' ? value : (node.condition?.min ?? null),
        max: bound === 'max' ? value : (node.condition?.max ?? null),
      },
    });
  };

  return (
    <section className="card node-editor" aria-label="Édition du nœud">
      <div className="card-header">
        <h2>Nœud</h2>
        <span className="badge badge-neutral" title="Identifiant du nœud">
          {node.id || '—'}
        </span>
      </div>

      <div className="card-body">
        {/* --- Type --- */}
        <div className="field">
          <label className="field-label" htmlFor="node-editor-type">
            Type
          </label>
          <select
            id="node-editor-type"
            className="select"
            value={type}
            onChange={handleTypeChange}
            disabled={disabled}
          >
            {NODE_TYPE_LIST.map((t) => (
              <option key={t} value={t}>
                {NODE_TYPE_LABELS[t]} ({t})
              </option>
            ))}
          </select>
        </div>

        {/* --- Libellé --- */}
        <div className="field">
          <label className="field-label" htmlFor="node-editor-label">
            Libellé
          </label>
          <input
            id="node-editor-label"
            className="input"
            type="text"
            value={node.label ?? ''}
            placeholder="Texte affiché sur le nœud"
            maxLength={80}
            onChange={(e) => emit({ label: e.target.value })}
            disabled={disabled}
          />
        </div>

        {/* --- Champs selon le type --- */}
        {type === NODE_TYPES.CONDITION && (
          <>
            <div className="field">
              <label className="field-label" htmlFor="node-editor-metric">
                Métrique
              </label>
              <select
                id="node-editor-metric"
                className="select"
                value={metric}
                onChange={handleMetricChange}
                disabled={disabled}
              >
                {CONDITION_METRICS.map((m) => (
                  <option key={m} value={m}>
                    {METRIC_LABELS[m] ?? m}
                  </option>
                ))}
              </select>
            </div>

            <div className="field-inline">
              <NumberField
                id="node-editor-min"
                label={labels.min}
                value={node.condition?.min ?? null}
                min={bounds.min}
                max={bounds.max}
                onValue={handleBoundChange('min')}
                disabled={disabled}
              />
              <NumberField
                id="node-editor-max"
                label={labels.max}
                value={node.condition?.max ?? null}
                min={bounds.min}
                max={bounds.max}
                onValue={handleBoundChange('max')}
                disabled={disabled}
              />
            </div>

            <p className="field-hint">
              Le nœud passe par l'arête « true » si la métrique est comprise
              entre {labels.min.toLowerCase()} et {labels.max.toLowerCase()} ;
              sinon par l'arête « false ». Laissez vide pour ne pas borner.
            </p>
          </>
        )}

        {type === NODE_TYPES.ACTION && (
          <div className="field">
            <label className="field-label" htmlFor="node-editor-action">
              Action
            </label>
            <input
              id="node-editor-action"
              className="input"
              type="text"
              list="node-editor-actions"
              value={node.action ?? ''}
              placeholder="Action libre (ex. killPlayer)"
              maxLength={60}
              onChange={(e) => emit({ action: e.target.value })}
              disabled={disabled}
            />
            <datalist id="node-editor-actions">
              {ACTION_TYPES.map((a) => (
                <option key={a} value={a}>
                  {ACTION_LABELS[a] ?? a}
                </option>
              ))}
            </datalist>
            <p className="field-hint">
              Action libre : n'importe quel texte est accepté ; les actions
              connues sont suggérées ({ACTION_TYPES.join(', ')}).
            </p>
          </div>
        )}

        {(type === NODE_TYPES.START || type === NODE_TYPES.END) && (
          <p className="field-hint">
            Ce type de nœud n'a pas de champs supplémentaires : il marque le
            point d'entrée (start) ou de sortie (end) du mini-jeu.
          </p>
        )}
      </div>
    </section>
  );
}