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
