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

import { EventFields, Tests } from './Conditions.jsx';
import { METRICS } from '../match.js';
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
  event: 'Événement',
  [NODE_TYPES.START]: 'Début',
  [NODE_TYPES.CONDITION]: 'Condition',
  [NODE_TYPES.ACTION]: 'Action',
  [NODE_TYPES.END]: 'Fin',
});

/** Libellés français des métriques de condition. */
export const METRIC_LABELS = Object.freeze({
  ...METRICS,
  variable: 'Variable',
  kills: 'Joueurs tués (kills)',
  killsEvery: 'Tous les N kills',
  deaths: 'Morts (deaths)',
  days: 'Jours (days)',
  playersAlive: 'Joueurs vivants (playersAlive)',
  score: 'Score',
  roundTime: 'Temps du round (s)',
});

/** Libellés français des actions connues. */
export const ACTION_LABELS = Object.freeze({
  setVariable: 'Définir une variable',
  addVariable: 'Modifier une variable de…',
  showText: 'Afficher un texte UI',
  hideText: 'Masquer un texte UI',
  teleport: 'Téléporter',
  lockMovement: 'Bloquer les déplacements',
  unlockMovement: 'Autoriser les déplacements',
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
  actor: 'Joueur actif',
  victim: 'Victime',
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
});

/**
 * Libellés des champs min/max selon la métrique : « jours » pour `days`,
 * « cible/kills » pour les métriques de tués/morts, « joueurs » sinon.
 *
 * @param {string} metric métrique de la condition
 * @returns {{min: string, max: string}} libellés des deux bornes
 */
export function boundLabels(metric) {
  if (['variable', 'remaining'].includes(metric)) return { min: 'Minimum', max: 'Maximum' };
  if (['round', 'rounds', 'wins'].includes(metric)) return { min: 'Minimum', max: 'Maximum' };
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
export default function NodeEditor({ bp, node, onChange, disabled = false }) {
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
    if (nextType === 'event') patch.event = 'kill';
    if (nextType === NODE_TYPES.CONDITION && !node.condition) {
      patch.condition = { metric: CONDITION_METRICS[0], min: null, max: null };
    }
    if (nextType === NODE_TYPES.ACTION && !(Array.isArray(node.actions) && node.actions.length)) {
      patch.actions = [createAction('broadcastMessage')];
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
        ...(nextMetric === 'killsEvery' ? { every: 3 } : {}),
        ...(node.condition.tests ? { tests: node.condition.tests, mode: node.condition.mode } : {}),
        ...(nextMetric === 'variable' ? { variable: bp.variables[0]?.name ?? '' } : {}),
        ...(nextMetric === 'state' ? { state: bp.rules.playing } : {}),
        min: null,
        max: null,
      },
    });
  };

  /** Mise à jour d'une borne (min/max) de la condition. */
  const handleBoundChange = (bound) => (value) => {
    emit({
      condition: {
        ...node.condition,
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
    emitActions([...actions, createAction('broadcastMessage')]);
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
    if ('state' in fresh) fresh.state = bp.rules.playing;
    if ('variable' in fresh) fresh.variable = bp.variables[0]?.name ?? '';
    if ('element' in fresh) fresh.element = bp.ui?.labels[0]?.id ?? '';

    const prev = actions[index] ?? {};
    for (const param of ACTION_PARAMS[nextType] ?? []) {
      if (prev[param] !== undefined && prev[param] !== null) fresh[param] = prev[param];
    }
    if (['showText', 'hideText'].includes(nextType) && !['showText', 'hideText'].includes(prev.type))
      fresh.target = 'all';
    emitActions(actions.map((a, i) => (i === index ? fresh : a)));
  };

  const updateActionParam = (index, param, value) => {
    emitActions(actions.map((a, i) => (i === index ? { ...a, [param]: value } : a)));
  };

  /** Rendu d'un paramètre d'action. */
  const renderParam = (action, index, param) => {
    const id = `node-editor-action-${index}-${param}`;
    if (param === 'mode')
      return (
        <label key={param}>
          Destination
          <select
            className="select"
            value={action.mode}
            onChange={(e) => updateActionParam(index, param, e.target.value)}
          >
            <option value="fixed">Point précis</option>
            <option value="random">Point aléatoire parmi la liste</option>
            <option value="radius">Dans un rayon autour d’un point tiré au sort</option>
          </select>
        </label>
      );
    if (param === 'points') {
      const points = action.points;
      const save = (next) => updateActionParam(index, 'points', next);
      return (
        <div key={param}>
          {points.slice(0, action.mode === 'fixed' ? 1 : points.length).map((pt, i) => (
            <div className="line" key={i}>
              {['x', 'y'].map((k) => (
                <label key={k}>
                  {k.toUpperCase()} {i + 1}
                  <input
                    type="number"
                    className="input"
                    value={pt[k]}
                    onChange={(e) =>
                      save(
                        points.map((p, j) =>
                          j === i
                            ? { ...p, [k]: e.target.value === '' ? '' : Number(e.target.value) }
                            : p,
                        ),
                      )
                    }
                  />
                </label>
              ))}
              {action.mode !== 'fixed' && points.length > 1 && (
                <button className="btn" onClick={() => save(points.filter((_, j) => i !== j))}>
                  ×
                </button>
              )}
            </div>
          ))}
          {action.mode !== 'fixed' && (
            <button
              className="btn btn-sm"
              disabled={points.length >= 64}
              onClick={() => save([...points, { x: 0, y: 0 }])}
            >
              + Ajouter un point
            </button>
          )}
        </div>
      );
    }
    if (param === 'radius')
      return action.mode === 'radius' ? (
        <label key={param}>
          Rayon
          <input
            className="input"
            type="number"
            min="0"
            value={action.radius}
            onChange={(e) =>
              updateActionParam(index, param, e.target.value === '' ? '' : Number(e.target.value))
            }
          />
        </label>
      ) : null;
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
    const set = (value) => updateActionParam(index, param, value);
    if (['state', 'value'].includes(param))
      return (
        <label className="field" key={param}>
          {param === 'state'
            ? 'État libre'
            : action.type === 'addVariable'
              ? 'Variation (+ ou −)'
              : 'Valeur'}
          <input
            className="input"
            list={param === 'state' ? 'states' : undefined}
            value={String(action[param])}
            onChange={(e) => set(e.target.value)}
          />
        </label>
      );
    if (['target', 'variable', 'element'].includes(param)) {
      const options =
        param === 'target'
          ? TARGETS
          : param === 'variable'
            ? bp.variables.map((v) => v.name)
            : (bp.ui?.labels.map((l) => l.id) ?? []);
      return (
        <label className="field" key={param}>
          {{ target: 'Cible', variable: 'Variable', element: 'Texte UI' }[param]}
          <select className="select" value={action[param]} onChange={(e) => set(e.target.value)}>
            <option value="">Choisir…</option>
            {options.map((o) => (
              <option value={o} key={o}>
                {param === 'target' &&
                action.type === 'declareWinner' &&
                bp.rules.teams?.length &&
                o === 'leader'
                  ? 'Équipe en tête aux points'
                  : param === 'target'
                    ? TARGET_LABELS[o]
                    : o}
              </option>
            ))}
          </select>
          {!options.length && (
            <small>
              {param === 'element' ? 'Importez un écran' : 'Ajoutez une variable'} dans Partie.
            </small>
          )}
        </label>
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
            placeholder={
              param === 'item'
                ? "Nom de l'objet"
                : action.type === 'showText'
                  ? 'Texte du Label par défaut'
                  : 'Message à tous'
            }
            maxLength={param === 'item' ? 60 : 200}
            onChange={(e) => updateActionParam(index, param, e.target.value)}
            disabled={disabled}
          />
          {param === 'message' && (
            <div className="tokens">
              {[...Object.keys(METRICS), ...bp.variables.map((v) => v.name)].map((k) => (
                <button key={k} onClick={() => set(action.message + '{' + k + '}')}>
                  {'{' + k + '}'}
                </button>
              ))}
            </div>
          )}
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
        <datalist id="states">
          {[
            bp.rules.waiting,
            bp.rules.starting,
            bp.rules.playing,
            bp.rules.finished,
            ...GAME_STATES,
          ].map((s, i) => (
            <option key={i} value={s} />
          ))}
        </datalist>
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
                {NODE_TYPE_LABELS[t]}
              </option>
            ))}
          </select>
          <small>Changer le type détache les liens de ce nœud.</small>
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

        {type === 'event' && <EventFields {...{ node, emit }} />}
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

            {metric === 'variable' && (
              <label className="field">
                Variable
                <select
                  className="select"
                  value={node.condition.variable}
                  onChange={(e) => emit({ condition: { ...node.condition, variable: e.target.value } })}
                >
                  <option value="">Choisir…</option>
                  {bp.variables.map((v) => (
                    <option key={v.name}>{v.name}</option>
                  ))}
                </select>
              </label>
            )}
            {metric === 'killsEvery' ? (
              <>
                <NumberField
                  id="kill-interval"
                  label="Nombre de kills par palier"
                  min={1}
                  max={9999}
                  value={node.condition.every}
                  onValue={(every) => emit({ condition: { ...node.condition, every } })}
                />
                <p className="field-hint">
                  Reliez l’événement Élimination à cette condition.
                  {node.condition.every > 0 &&
                    ' Vrai à ' +
                      [1, 2, 3].map((i) => i * node.condition.every).join(', ') +
                      '… kills pour chaque joueur.'}
                </p>
              </>
            ) : metric === 'state' ? (
              <label className="field">
                État attendu
                <input
                  className="input"
                  list="states"
                  value={node.condition.state}
                  onChange={(e) => emit({ condition: { ...node.condition, state: e.target.value } })}
                />
              </label>
            ) : (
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
            )}
            <Tests condition={node.condition} {...{ bp, emit }} />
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
            Ce type de nœud n'a pas de champs supplémentaires : il marque le point d'entrée (start) ou de
            sortie (end) du mini-jeu.
          </p>
        )}
      </div>
    </section>
  );
}
