import { useState } from 'react';
import { Users, Timer, Monitor, Braces, Waypoints } from 'lucide-react';
import { readScreen, defaults } from '../match.js';
import { literal } from '../simulation.js';

export default function Settings({ bp, update }) {
  const [error, setError] = useState('');
  function fields(labels, numeric = false) {
    return (
      <div className="pair">
        {Object.entries(labels).map(([k, label]) => (
          <label key={k}>
            {label}
            <input
              className="input"
              type={numeric ? 'number' : 'text'}
              value={bp.rules[k] ?? defaults[k]}
              onChange={(e) =>
                update({
                  rules: {
                    ...bp.rules,
                    [k]: numeric && e.target.value ? Number(e.target.value) : e.target.value,
                  },
                })
              }
            />
          </label>
        ))}
      </div>
    );
  }
  async function importScreen(e) {
    const file = e.target.files[0];
    e.target.value = '';
    if (!file) return;
    try {
      update({ ui: readScreen(await file.text(), file.name) });
      setError('');
    } catch (err) {
      setError(err.message);
    }
  }
  const teams = bp.rules.teams ?? [];
  const saveTeams = (next) => {
    const patch = { rules: { ...bp.rules, teams: next } };
    if (Boolean(next.length) !== Boolean(teams.length)) {
      const from = next.length ? 'survivor' : 'teamSurvivor';
      const event = next.length ? 'teamSurvivor' : 'survivor';
      // Keep the victory branch connected when switching a survival game between modes.
      if (!bp.nodes.some((n) => n.event === event)) {
        patch.nodes = bp.nodes.map((n) => {
          if (n.event !== from) return n;
          const label = ['Dernier en vie', 'Dernier survivant', 'Dernière équipe en vie'].includes(
            n.label,
          )
            ? next.length
              ? 'Dernière équipe en vie'
              : 'Dernier survivant'
            : n.label;
          return { ...n, event, label };
        });
      }
    }
    update(patch);
  };
  const editTeam = (index, patch) =>
    saveTeams(teams.map((t, i) => (i === index ? { ...t, ...patch } : t)));
  const vars = bp.variables;
  function change(index, patch) {
    update({ variables: vars.map((v, i) => (i === index ? { ...v, ...patch } : v)) });
  }
  return (
    <section className="settings">
      <h2>
        <Users />
        Salon
      </h2>
      {fields({ min: 'Joueurs minimum', max: 'Joueurs maximum' }, true)}
      {fields({ restart: 'Relance après la fin (s)' }, true)}
      <p className="field-hint">
        16 connexions au total. Les arrivants en cours de partie restent spectateurs et passent en
        priorité à la relance.
      </p>
      <h2>
        <Users />
        Équipes
      </h2>
      {!teams.length ? (
        <button
          className="btn"
          onClick={() =>
            saveTeams([
              { name: 'Rouge', spawns: [{ x: 100, y: 150 }] },
              { name: 'Bleu', spawns: [{ x: 500, y: 300 }] },
            ])
          }
        >
          Activer les équipes
        </button>
      ) : (
        <>
          <p className="field-hint">
            Répartition équilibrée à l’arrivée. Les tirs alliés sont bloqués. Chaque point gagné compte
            aussi pour l’équipe. Le départ le moins utilisé est attribué à chaque joueur.
          </p>
          {teams.map((team, i) => {
            const setPoints = (spawns) => editTeam(i, { spawns });
            return (
              <div key={i} className="team-editor">
                <div className="line">
                  <input
                    className="input"
                    aria-label={'Nom de l’équipe ' + (i + 1)}
                    value={team.name}
                    onChange={(e) => editTeam(i, { name: e.target.value })}
                  />
                  {teams.length > 2 && (
                    <button
                      className="btn btn-sm"
                      aria-label={'Supprimer ' + team.name}
                      onClick={() => saveTeams(teams.filter((t) => t !== team))}
                    >
                      ×
                    </button>
                  )}
                </div>
                {team.spawns.map((pt, j) => (
                  <div className="line" key={j}>
                    {['x', 'y'].map((k) => (
                      <label key={k} className="field">
                        {k.toUpperCase()} {j + 1}
                        <input
                          className="input"
                          type="number"
                          aria-label={team.name + ' ' + k.toUpperCase() + ' ' + (j + 1)}
                          value={pt[k]}
                          onChange={(e) =>
                            setPoints(
                              team.spawns.map((v, n) =>
                                n === j
                                  ? { ...v, [k]: e.target.value === '' ? '' : Number(e.target.value) }
                                  : v,
                              ),
                            )
                          }
                        />
                      </label>
                    ))}
                    {team.spawns.length > 1 && (
                      <button
                        className="btn btn-sm"
                        aria-label={'Retirer le départ ' + (j + 1)}
                        onClick={() => setPoints(team.spawns.filter((_, n) => n !== j))}
                      >
                        ×
                      </button>
                    )}
                  </div>
                ))}
                <button
                  className="btn btn-sm"
                  disabled={team.spawns.length >= 64}
                  onClick={() => setPoints([...team.spawns, { x: 0, y: 0 }])}
                >
                  + Point de départ
                </button>
              </div>
            );
          })}
          <div className="line">
            <button
              className="btn btn-sm"
              disabled={teams.length >= bp.rules.max}
              onClick={() =>
                saveTeams([...teams, { name: 'Équipe ' + (teams.length + 1), spawns: [{ x: 0, y: 0 }] }])
              }
            >
              + Équipe
            </button>
            <button className="btn btn-sm" onClick={() => saveTeams([])}>
              Mode individuel
            </button>
          </div>
          <p className="field-hint">
            Reliez « Dernière équipe en vie » à « Déclarer vainqueur » avec la cible Joueur actif pour
            récompenser toute son équipe.
          </p>
        </>
      )}
      <h2>
        <Timer />
        Démarrage
      </h2>
      {fields(
        { delay: 'Délai normal (s)', fastDelay: 'Délai rapide (s)', fastAt: 'Seuil rapide (joueurs)' },
        true,
      )}
      <p className="field-hint">
        Dès {bp.rules.fastAt} joueurs, le temps restant passe à {bp.rules.fastDelay} s au maximum. Sous{' '}
        {bp.rules.min} joueurs, le décompte s’annule.
      </p>
      <h2>
        <Waypoints />
        Manches
      </h2>
      {fields(
        { rounds: 'Nombre de manches', duration: 'Durée (s)', intermission: 'Pause entre manches (s)' },
        true,
      )}
      <p className="field-hint">
        Durée 0 pour jouer jusqu’au nœud Fin. Les scores se cumulent. Le plus de manches gagnées
        détermine la victoire.
      </p>
      <h2>
        <Waypoints />
        États de partie
      </h2>
      {fields({ waiting: 'Attente', starting: 'Décompte', playing: 'En jeu', finished: 'Fin' })}
      <p className="field-hint">Créez d’autres états avec l’action « Changer l’état ».</p>
      <h2>
        <Braces />
        Variables de partie
      </h2>
      {vars.map((v, i) => (
        <div className="line" key={i}>
          <input
            className="input"
            placeholder="Nom"
            aria-label="Nom de variable"
            value={v.name}
            onChange={(e) => change(i, { name: e.target.value })}
          />
          <input
            className="input"
            placeholder="Valeur"
            aria-label="Valeur initiale"
            value={String(v.value)}
            onChange={(e) => change(i, { value: literal(e.target.value) })}
          />
          <button
            className="btn"
            title="Supprimer la variable"
            onClick={() => update({ variables: vars.filter((_, j) => i !== j) })}
          >
            ×
          </button>
        </div>
      ))}
      <button
        className="btn btn-sm"
        onClick={() => update({ variables: [...vars, { name: '', value: 0 }] })}
      >
        + Ajouter une variable
      </button>
      <h2>
        <Monitor />
        Écran UI Editor
      </h2>
      <label className="btn btn-sm">
        Importer un écran .yml
        <input className="sr-only" type="file" accept=".yml,.yaml" onChange={importScreen} />
      </label>
      {error && <p className="message-error">{error}</p>}
      {bp.ui ? (
        <>
          <p className="field-hint">
            <code>{bp.ui.file}</code> ·{' '}
            {bp.ui.source
              ? 'Écran intégré et envoyé à la connexion.'
              : 'Réimportez cet écran pour l’intégrer au YAML.'}
          </p>
          <code>{bp.ui.labels.map((l) => l.id).join(' · ')}</code>
        </>
      ) : (
        <p className="field-hint">
          Dans UI Editor, donnez un Id à chaque Label, puis importez le YAML ici pour cibler ces textes.
        </p>
      )}
    </section>
  );
}
