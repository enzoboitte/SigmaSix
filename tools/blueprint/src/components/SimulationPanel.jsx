import { useMemo, useState } from 'react';
import { DEFAULT_STATE, evaluateBlueprint } from '../blueprintEval.js';

const FIELDS = [
  { key: 'days', label: 'Jours' },
  { key: 'kills', label: 'Kills' },
  { key: 'deaths', label: 'Morts' },
  { key: 'playersAlive', label: 'Joueurs en vie' },
  { key: 'score', label: 'Score' },
  { key: 'roundTime', label: 'Temps de manche' },
];

const MAX_PATH_SHOWN = 60;
const MAX_LOG_SHOWN = 200;

function defaultInputs() {
  const out = {};
  for (const { key } of FIELDS) out[key] = DEFAULT_STATE[key];
  return out;
}

function nodeLabel(blueprint, id) {
  const node = blueprint?.nodes?.find((n) => n.id === id);
  return node?.label || node?.name || id;
}

export default function SimulationPanel({ blueprint, onSelectNode }) {
  const [inputs, setInputs] = useState(defaultInputs);

  const result = useMemo(() => {
    const initial = {};
    for (const { key } of FIELDS) {
      const n = Number(inputs[key]);
      if (inputs[key] !== '' && Number.isFinite(n)) initial[key] = n;
    }
    try {
      return evaluateBlueprint(blueprint, initial);
    } catch (err) {
      return { path: [], currentNode: null, errors: [String(err?.message || err)], finalState: null, log: [] };
    }
  }, [blueprint, inputs]);

  const path = result.path || [];
  const log = result.log || [];
  const errors = result.errors || [];
  const final = result.finalState;
  const ok = errors.length === 0;

  const setField = (key, value) => setInputs((prev) => ({ ...prev, [key]: value }));

  const nodeButton = (id, key) =>
    onSelectNode ? (
      <button key={key} type="button" className="btn btn-link sim-node" onClick={() => onSelectNode(id)} title={id}>
        {nodeLabel(blueprint, id)}
      </button>
    ) : (
      <span key={key} className="sim-node" title={id}>
        {nodeLabel(blueprint, id)}
      </span>
    );

  return (
    <section className="sim-panel">
      <header className="sim-header">
        <h3>Simulation</h3>
        <span className={`badge ${ok ? 'badge-ok' : 'badge-error'}`}>
          {ok ? 'Parcours valide' : `${errors.length} erreur(s)`}
        </span>
      </header>

      <form className="sim-inputs" onSubmit={(e) => e.preventDefault()}>
        {FIELDS.map(({ key, label }) => (
          <label key={key}>
            <span>{label}</span>
            <input
              type="number"
              value={inputs[key]}
              onChange={(e) => setField(key, e.target.value)}
            />
          </label>
        ))}
        <button type="button" className="btn" onClick={() => setInputs(defaultInputs())}>
          Réinitialiser
        </button>
      </form>

      {errors.length > 0 && (
        <ul className="message message-error">
          {errors.map((err, i) => (
            <li key={i}>{typeof err === 'string' ? err : err?.message || JSON.stringify(err)}</li>
          ))}
        </ul>
      )}

      <div className="sim-path">
        <h4>Chemin ({path.length} étape{path.length > 1 ? 's' : ''})</h4>
        {path.length === 0 ? (
          <p className="muted">Aucun nœud parcouru.</p>
        ) : (
          <ol>
            {path.slice(0, MAX_PATH_SHOWN).map((id, i) => (
              <li key={i}>{nodeButton(id, i)}</li>
            ))}
            {path.length > MAX_PATH_SHOWN && <li className="muted">… {path.length - MAX_PATH_SHOWN} de plus</li>}
          </ol>
        )}
      </div>

      <div className="sim-log">
        <h4>Journal</h4>
        {log.length === 0 ? (
          <p className="muted">Aucune action exécutée.</p>
        ) : (
          <ol>
            {log.slice(0, MAX_LOG_SHOWN).map((entry, i) => (
              <li key={i}>
                {nodeButton(entry.nodeId, `n${i}`)} — {entry.text}
              </li>
            ))}
            {log.length > MAX_LOG_SHOWN && <li className="muted">… {log.length - MAX_LOG_SHOWN} de plus</li>}
          </ol>
        )}
      </div>

      {final && (
        <div className="sim-final">
          <h4>État final</h4>
          <dl>
            {FIELDS.map(({ key, label }) => (
              <div key={key}>
                <dt>{label}</dt>
                <dd>{final[key]}</dd>
              </div>
            ))}
            <div>
              <dt>Phase</dt>
              <dd>{final.gameState}</dd>
            </div>
            <div>
              <dt>Gagnant</dt>
              <dd>{final.winner ?? '—'}</dd>
            </div>
            {final.items && Object.keys(final.items).length > 0 && (
              <div>
                <dt>Objets</dt>
                <dd>{Object.entries(final.items).map(([k, v]) => `${k} ×${v}`).join(', ')}</dd>
              </div>
            )}
          </dl>
          {final.messages?.length > 0 && (
            <ul className="sim-messages">
              {final.messages.map((m, i) => (
                <li key={i}>« {m} »</li>
              ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}
