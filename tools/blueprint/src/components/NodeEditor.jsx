/**
 * Panneau « Nœud » du blueprint — édition d'un nœud du graphe de mini-jeux.
 *
 * Rôle :
 * - afficher et éditer le type du nœud (start / condition / action / end) ;
 * - afficher et éditer son libellé ;
 * - afficher les champs propres au type :
 *   - `condition` : métrique + nombre de jours min/max (metric « days »)
 *     ou cible/kills min/max (metric « kills ») ;
 *   - `action`    : liste ordonnée d'actions (ajout, suppression,
 *     déplacement, paramètres propres à chaque type via `ACTION_PARAMS`) ;
 * - notifier chaque modification via `onChange(patch)` où `patch` est un
 *   objet partiel `{ type?, label?, condition?, actions? }` fusionné par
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
  ACTION_PARAMS,
  TARGETS,
  GAME_STATES,
  LIMITS,
  createAction,
  conditionBounds,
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
  score: 'Score',
  roundTime: 'Temps du round (s)',
});

/** Libellés français des actions connues. */
export const ACTION_LABELS = Object.freeze({
  killPlayer: 'Tuer des joueurs',
  eliminatePlayer: 'Éliminer des joueurs',
  revivePlayer: 'Ressusciter',
  healPlayer: 'Soigner',
  damagePlayer: 'Infliger des dégâts',
  advanceDay: 'Avancer les jours',
  giveItem: 'Donner un objet',
  removeItem: 'Retirer un objet',
  addScore: 'Ajouter du score',
  setGameState: "Changer l'état de partie",
  declareWinner: 'Déclarer vainqueur',
  wait: 'Attendre (s)',
  broadcastMessage: 'Message global',
});

/** Libellés français des cibles d'action. */
export const TARGET_LABELS = Object.freeze({
  random: 'Aléatoire',
  all: 'Tous',
  alive: 'Vivants',
  dead: 'Morts',
  lastKiller: 'Dernier tueur',
  leader: 'Leader',
});

/** Libellés français des états de partie. */
export const GAME_STATE_LABELS = Object.freeze({
  MENU: 'Menu',
  PLAYING: 'En jeu',
  ROUND_END: 'Fin de round',
  RESULTS: 'Résultats',
});

/** Libellé du paramètre `amount` selon le type d'action. */
function amountLabel(type) {
  if (type === 'wait') return 'Secondes';
  if (type === 'advanceDay') return 'Jours';
  if (type === 'addScore') return 'Points';
  if (type === 'healPlayer' || type === 'damagePlayer') return 'Quantité';
  return 'Nombre';
}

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
  if (metric === 'score') return { min: 'Score min', max: 'Score max' };
  if (metric === 'roundTime') return { min: 'Temps min (s)', max: 'Temps max (s)' };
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
 *   modification avec un patch partiel `{ type?, label?, condition?, actions? }`
 * @param {boolean} [props.disabled] désactive tous les champs
 * @returns {JSX.Element}
 */
export default function NodeEditor({ node, onChange, disabled = false }) {
  const metric = node?.condition?.metric ?? CONDITION_METRICS[0];
  const bounds = BOUNDS[metric] ?? conditionBounds(metric);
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
    if (nextType === NODE_TYPES.ACTION && !(Array.isArray(node.actions) && node.actions.length)) {
      patch.actions = [createAction(ACTION_TYPES[0])];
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

  const actions = Array.isArray(node.actions) ? node.actions : [];
  const maxActions = LIMITS.actions.max;

  /** Émet la nouvelle liste d'actions. */
  const emitActions = (next) => emit({ actions: next });

  const addAction = () => {
    if (actions.length >= maxActions) return;
    emitActions([...actions, createAction(ACTION_TYPES[0])]);
  };

  const removeAction = (index) => {
    emitActions(actions.filter((_, i) => i !== index));
  };

  const moveAction = (index, delta) => {
    const target = index + delta;
    if (target < 0 || target >= actions.length) return;
    const next = actions.slice();
    [next[index], next[target]] = [next[target], next[index]];
    emitActions(next);
  };

  /** Changement de type : nouvelle action, en conservant les paramètres communs. */
  const changeActionType = (index, nextType) => {
    if (!ACTION_TYPES.includes(nextType)) return;
    const fresh = createAction(nextType);
    const prev = actions[index] ?? {};
    for (const param of ACTION_PARAMS[nextType] ?? []) {
      if (prev[param] !== undefined && prev[param] !== null) fresh[param] = prev[param];
    }
    emitActions(actions.map((a, i) => (i === index ? fresh : a)));
  };

  const updateActionParam = (index, param, value) => {
    emitActions(actions.map((a, i) => (i === index ? { ...a, [param]: value } : a)));
  };

  /** Rendu d'un paramètre d'action. */
  const renderParam = (action, index, param) => {
    const id = `node-editor-action-${index}-${param}`;
    if (param === 'amount') {
      return (
        <NumberField
          key={param}
          id={id}
          label={amountLabel(action.type)}
          value={action.amount ?? null}
          min={LIMITS.amount.min}
          max={LIMITS.amount.max}
          onValue={(v) => updateActionParam(index, 'amount', v ?? LIMITS.amount.min)}
          disabled={disabled}
        />
      );
    }
    if (param === 'target' || param === 'state') {
      const options = param === 'target' ? TARGETS : GAME_STATES;
      const optionLabels = param === 'target' ? TARGET_LABELS : GAME_STATE_LABELS;
      return (
        <div className="field" key={param}>
          <label className="field-label" htmlFor={id}>
            {param === 'target' ? 'Cible' : 'État'}
          </label>
          <select
            id={id}
            className="select"
            value={action[param] ?? options[0]}
            onChange={(e) => updateActionParam(index, param, e.target.value)}
            disabled={disabled}
          >
            {options.map((o) => (
              <option key={o} value={o}>
                {optionLabels[o] ?? o}
              </option>
            ))}
          </select>
        </div>
      );
    }
    if (param === 'item' || param === 'message') {
      return (
        <div className="field" key={param}>
          <label className="field-label" htmlFor={id}>
            {param === 'item' ? 'Objet' : 'Message'}
          </label>
          <input
            id={id}
            className="input"
            type="text"
            value={action[param] ?? ''}
            placeholder={param === 'item' ? "Nom de l'objet" : 'Texte affiché à tous'}
            maxLength={param === 'item' ? 60 : 200}
            onChange={(e) => updateActionParam(index, param, e.target.value)}
            disabled={disabled}
          />
        </div>
      );
    }
    return null;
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
            <span className="field-label">
              Actions ({actions.length}/{maxActions})
            </span>
            <ol className="action-list">
              {actions.map((action, index) => {
                const params = ACTION_PARAMS[action.type] ?? [];
                return (
                  <li className="action-item" key={index}>
                    <div className="action-item-header">
                      <span className="badge badge-neutral">{index + 1}</span>
                      <select
                        className="select"
                        aria-label={`Type de l'action ${index + 1}`}
                        value={ACTION_TYPES.includes(action.type) ? action.type : ''}
                        onChange={(e) => changeActionType(index, e.target.value)}
                        disabled={disabled}
                      >
                        {!ACTION_TYPES.includes(action.type) && (
                          <option value="" disabled>
                            {String(action.type ?? '—')} (inconnue)
                          </option>
                        )}
                        {ACTION_TYPES.map((a) => (
                          <option key={a} value={a}>
                            {ACTION_LABELS[a] ?? a}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        className="btn btn-sm btn-icon"
                        title="Monter"
                        aria-label={`Monter l'action ${index + 1}`}
                        onClick={() => moveAction(index, -1)}
                        disabled={disabled || index === 0}
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm btn-icon"
                        title="Descendre"
                        aria-label={`Descendre l'action ${index + 1}`}
                        onClick={() => moveAction(index, 1)}
                        disabled={disabled || index === actions.length - 1}
                      >
                        ↓
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm btn-icon"
                        title="Supprimer"
                        aria-label={`Supprimer l'action ${index + 1}`}
                        onClick={() => removeAction(index)}
                        disabled={disabled || actions.length <= LIMITS.actions.min}
                      >
                        ✕
                      </button>
                    </div>
                    {params.length > 0 && (
                      <div className="action-params">
                        {params.map((param) => renderParam(action, index, param))}
                      </div>
                    )}
                  </li>
                );
              })}
            </ol>
            <button
              type="button"
              className="btn btn-sm"
              onClick={addAction}
              disabled={disabled || actions.length >= maxActions}
            >
              + Ajouter une action
            </button>
            <p className="field-hint">Les actions sont exécutées dans l'ordre.</p>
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