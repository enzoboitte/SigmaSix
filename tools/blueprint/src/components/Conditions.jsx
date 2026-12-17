import { EVENTS, METRICS, OPS, zoneDefaults } from '../match.js';

export function EventFields({ node, emit }) {
  return (
    <>
      <label className="field">
        Déclencheur
        <select
          className="select"
          value={node.event}
          onChange={(e) =>
            emit({
              event: e.target.value,
              ...(e.target.value === 'zone' ? { zone: node.zone ?? { ...zoneDefaults } } : {}),
            })
          }
        >
          {Object.entries(EVENTS).map(([key, label]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </select>
      </label>
      {node.event === 'zone' && (
        <>
          <div className="pair">
            {Object.entries({
              name: 'Nom de la zone',
              seconds: 'Présence continue (s)',
              x: 'Centre X',
              y: 'Centre Y',
              radius: 'Rayon',
            }).map(([k, label]) => (
              <label key={k}>
                {label}
                <input
                  type={k === 'name' ? 'text' : 'number'}
                  className="input"
                  value={node.zone[k]}
                  onChange={(e) =>
                    emit({
                      zone: {
                        ...node.zone,
                        [k]: k === 'name' || !e.target.value ? e.target.value : Number(e.target.value),
                      },
                    })
                  }
                />
              </label>
            ))}
          </div>
          <p className="field-hint">Une fois par entrée. Sortir ou mourir interrompt la capture.</p>
        </>
      )}
    </>
  );
}

export function Tests({ condition: c, bp, emit }) {
  const tests = c.tests ?? [];
  const save = (next) => emit({ condition: { ...c, mode: c.mode ?? 'all', tests: next } });
  const keys = [...Object.keys(METRICS), ...bp.variables.map((v) => v.name)];
  return (
    <>
      {tests.length > 0 && (
        <label>
          Combiner les conditions
          <select
            className="select"
            value={c.mode}
            onChange={(e) => emit({ condition: { ...c, mode: e.target.value } })}
          >
            <option value="all">ET · toutes vraies</option>
            <option value="any">OU · au moins une vraie</option>
          </select>
        </label>
      )}
      {tests.map((t, i) => {
        const change = (patch) => save(tests.map((x, j) => (i === j ? { ...x, ...patch } : x)));
        return (
          <div key={i} className="line">
            <select
              className="select"
              aria-label="Valeur à tester"
              value={t.key}
              onChange={(e) => change({ key: e.target.value })}
            >
              {keys.map((k) => (
                <option key={k} value={k}>
                  {METRICS[k] ?? k}
                </option>
              ))}
            </select>
            <select
              className="select op"
              aria-label="Comparaison"
              value={t.op}
              onChange={(e) => change({ op: e.target.value })}
            >
              {OPS.map((op) => (
                <option key={op}>{op}</option>
              ))}
            </select>
            <input
              className="input"
              aria-label="Comparer à"
              placeholder="{score}"
              value={String(t.value)}
              onChange={(e) => change({ value: e.target.value })}
            />
            <button className="btn" onClick={() => save(tests.filter((_, j) => i !== j))}>
              ×
            </button>
          </div>
        );
      })}
      <button
        className="btn btn-sm"
        onClick={() => save([...tests, { key: 'state', op: '=', value: bp.rules.playing }])}
      >
        + Ajouter un test
      </button>
      <p className="field-hint">
        Comparez à une valeur ou à une variable entre accolades, par exemple {'{bonus}'}.
      </p>
    </>
  );
}
