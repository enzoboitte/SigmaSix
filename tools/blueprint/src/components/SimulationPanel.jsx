import { useState, useEffect } from 'react';
import { CONNECTION_LIMIT } from '../match.js';
import { Match } from '../simulation.js';

export default function SimulationPanel({ bp, setTrace }) {
  const [match, setMatch] = useState(() => new Match(bp));
  const [error, setError] = useState('');
  const [, refresh] = useState(0);
  const [player, pick] = useState('');
  const m = match;
  useEffect(() => {
    setMatch(new Match(bp));
    setError('');
    pick('');
    setTrace([]);
  }, [bp, setTrace]);
  function reset() {
    setMatch(new Match(bp));
    setError('');
    pick('');
    setTrace([]);
  }
  if (m.bp !== bp) return null;
  function act(fn) {
    try {
      fn();
      setTrace([...m.trace]);
      refresh((x) => x + 1);
    } catch (err) {
      setError(err.message);
    }
  }
  const connected = m.players.length + m.spectators.length;
  const watching =
    m.active || m.intermission || m.state === m.rules.finished || m.players.length >= m.rules.max;
  const actor = m.players.find((p) => p.name === player) ?? m.players[0];
  const zones = bp.nodes.filter((n) => n.type === 'event' && n.event === 'zone');
  return (
    <section className="sim-panel">
      <div className="sim-header">
        <strong>
          Manche {m.round}/{m.rules.rounds} · {m.state} ·{' '}
          {m.remaining ? m.remaining + ' s' : m.roundTime + ' s'}
        </strong>
        <button className="btn btn-sm" onClick={reset}>
          Réinitialiser
        </button>
      </div>
      {m.teams.map((t) => (
        <div key={t.name} className="team-summary">
          <strong>{t.name}</strong>
          <span>
            {t.score} pts · {t.wins} manches gagnées
          </span>
          <small>
            {m.players
              .filter((p) => p.team === t)
              .map((p) => p.name)
              .join(' · ') || 'En attente'}
          </small>
        </div>
      ))}
      {error && <p className="message-error">{error}</p>}
      {m.winner && <strong>Victoire de {m.winner}</strong>}
      {m.state === m.rules.finished && <p>Retour au salon dans {m.remaining} s</p>}
      <fieldset disabled={!!error}>
        <div className="btn-row">
          <button
            className="btn launch"
            disabled={connected >= CONNECTION_LIMIT}
            onClick={() => act(() => m.join())}
          >
            {watching ? '+ Spectateur' : '+ Joueur'} ({connected}/{CONNECTION_LIMIT})
          </button>
          {[1, 5, 30].map((t) => (
            <button className="btn btn-sm" key={t} onClick={() => act(() => m.tick(t))}>
              +{t} s
            </button>
          ))}
        </div>
        <p className="field-hint">
          {m.players.length}/{bp.rules.max} participants · {m.spectators.length} spectateurs
        </p>
        {m.spectators.map((p) => (
          <div key={p.name} className="line">
            <small>{p.name} · Spectateur</small>
            <button
              className="btn btn-sm"
              aria-label={'Déconnecter ' + p.name}
              onClick={() => act(() => m.leave(p))}
            >
              ×
            </button>
          </div>
        ))}
        {actor && (
          <>
            <p className="field-hint">Sélectionnez le joueur qui agit, puis sa cible.</p>
            {m.players.map((p) => (
              <div key={p.name} className="line">
                <label>
                  <input type="radio" name="actor" checked={actor === p} onChange={() => pick(p.name)} />
                  {p.name}
                </label>
                <small>
                  {p.hp} PV · {p.kills} élim. · {p.score} pts
                </small>
                <button
                  className="btn btn-sm"
                  disabled={
                    !m.active || !actor.hp || !p.hp || actor === p || !!(p.team && p.team === actor.team)
                  }
                  onClick={() =>
                    act(() => {
                      m.damage(p, 100, actor);
                      m.run();
                    })
                  }
                >
                  Éliminer
                </button>
                <button className="btn btn-sm" title="Déconnecter" onClick={() => act(() => m.leave(p))}>
                  ×
                </button>
              </div>
            ))}
            {zones.length > 0 && (
              <>
                <h3>Position de {actor.name}</h3>
                <div className="btn-row">
                  {zones.map((n) => (
                    <button
                      key={n.id}
                      className="btn btn-sm"
                      disabled={actor.locked || !actor.hp || !m.active}
                      onClick={() => act(() => m.move(actor, n.zone.x, n.zone.y))}
                    >
                      {n.zone.name} · {Math.min(actor.zones[n.id] ?? 0, n.zone.seconds)}/{n.zone.seconds}{' '}
                      s
                    </button>
                  ))}
                  <button className="btn btn-sm" onClick={() => act(() => m.move(actor, null, null))}>
                    Sortir
                  </button>
                </div>
              </>
            )}
          </>
        )}
      </fieldset>
      {actor && (
        <>
          <div>
            {actor.locked ? 'Déplacements bloqués' : 'Déplacements libres'} ·{' '}
            {actor.x == null ? 'Position inconnue' : Math.round(actor.x) + ', ' + Math.round(actor.y)}
          </div>
          <h3>Affichage de {actor.name}</h3>
          {Object.entries(actor.hud).map(([id, text]) => (
            <div className="hud" key={id}>
              <small>{id}</small> {m.format(text, actor)}
            </div>
          ))}
          <code>
            {Object.entries(m.values(actor))
              .map(([k, v]) => k + ' = ' + v)
              .join(' · ')}
          </code>
        </>
      )}
      <h3>Journal des événements</h3>
      <div className="journal">
        {m.log.map((line, i) => (
          <div key={i}>{line}</div>
        ))}
      </div>
    </section>
  );
}
