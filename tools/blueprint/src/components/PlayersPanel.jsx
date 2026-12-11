/**
 * Panneau « Joueurs » du blueprint.
 *
 * Rôle :
 * - afficher la liste des joueurs avec leur statut (alive / eliminated) ;
 * - éliminer ou reprendre un joueur (bouton par joueur) ;
 * - ajouter / supprimer des joueurs ;
 * - afficher le compteur de survivants.
 *
 * Le panneau est contrôlé : il reçoit la liste des joueurs et notifie les
 * changements via `onChange`. Deux formats sont acceptés pour `players` :
 * - `string[]` (format du fichier `round.yml`) : chaque joueur est alors
 *   « alive » par défaut ;
 * - `{ name, status }[]` : statut explicite (`'alive'` ou `'eliminated'`).
 *
 * `onChange` renvoie toujours le format `{ name, status }[]` ; l'appelant
 * décide de la représentation à conserver (le schéma du YAML ne retient que
 * les noms).
 */

import { useMemo, useState } from 'react';

/** Statuts possibles d'un joueur. */
export const PLAYER_STATUS = Object.freeze({
  ALIVE: 'alive',
  ELIMINATED: 'eliminated',
});

/** Libellés français des statuts. */
export const STATUS_LABELS = Object.freeze({
  [PLAYER_STATUS.ALIVE]: 'En jeu',
  [PLAYER_STATUS.ELIMINATED]: 'Éliminé',
});

/**
 * Normalise la liste de joueurs reçue en `{ name, status }[]`.
 * Accepte `string[]` ou `{ name, status }[]` ; ignore les entrées vides.
 *
 * @param {Array<string|{name?: string, status?: string}>} players
 * @returns {{name: string, status: string}[]}
 */
export function normalizePlayers(players) {
  if (!Array.isArray(players)) return [];
  return players
    .map((p) => {
      if (typeof p === 'string') {
        return { name: p.trim(), status: PLAYER_STATUS.ALIVE };
      }
      if (p && typeof p === 'object') {
        const name = typeof p.name === 'string' ? p.name.trim() : '';
        const status = p.status === PLAYER_STATUS.ELIMINATED
          ? PLAYER_STATUS.ELIMINATED
          : PLAYER_STATUS.ALIVE;
        return { name, status };
      }
      return { name: '', status: PLAYER_STATUS.ALIVE };
    })
    .filter((p) => p.name !== '');
}

/**
 * Panneau de gestion des joueurs.
 *
 * @param {object} props
 * @param {Array<string|{name: string, status?: string}>} props.players liste des joueurs
 * @param {(players: {name: string, status: string}[]) => void} [props.onChange] appelé à chaque modification
 * @param {number} [props.maxPlayers] borne supérieure (désactive l'ajout au-delà)
 * @param {boolean} [props.disabled] désactive toutes les actions
 */
export default function PlayersPanel({ players, onChange, maxPlayers, disabled = false }) {
  const [newName, setNewName] = useState('');

  const list = useMemo(() => normalizePlayers(players), [players]);

  const aliveCount = useMemo(
    () => list.filter((p) => p.status === PLAYER_STATUS.ALIVE).length,
    [list],
  );

  const atLimit = typeof maxPlayers === 'number' && list.length >= maxPlayers;

  const emit = (next) => {
    if (typeof onChange === 'function') onChange(next);
  };

  const handleAdd = (event) => {
    event.preventDefault();
    const name = newName.trim();
    if (name === '' || atLimit || disabled) return;
    emit([...list, { name, status: PLAYER_STATUS.ALIVE }]);
    setNewName('');
  };

  const handleRemove = (index) => {
    if (disabled) return;
    emit(list.filter((_, i) => i !== index));
  };

  const handleToggle = (index) => {
    if (disabled) return;
    emit(
      list.map((p, i) =>
        i === index
          ? {
              ...p,
              status:
                p.status === PLAYER_STATUS.ALIVE
                  ? PLAYER_STATUS.ELIMINATED
                  : PLAYER_STATUS.ALIVE,
            }
          : p,
      ),
    );
  };

  return (
    <section className="card players-panel" aria-label="Gestion des joueurs">
      <div className="card-header">
        <h2>Joueurs</h2>
        <span
          className={`badge ${aliveCount > 0 ? 'badge-ok' : 'badge-error'}`}
          title="Nombre de survivants"
        >
          {aliveCount} / {list.length} survivant{aliveCount > 1 ? 's' : ''}
        </span>
      </div>

      <div className="card-body">
        {list.length === 0 ? (
          <p className="message-empty">Aucun joueur. Ajoutez-en au moins deux.</p>
        ) : (
          <ul className="list">
            {list.map((player, index) => {
              const isAlive = player.status === PLAYER_STATUS.ALIVE;
              return (
                <li
                  key={`${player.name}-${index}`}
                  className={`list-item${isAlive ? '' : ' is-out'}`}
                >
                  <span className="list-item-main">
                    <span className="list-item-name">{player.name}</span>
                    <span
                      className={`badge ${isAlive ? 'badge-playing' : 'badge-error'}`}
                    >
                      {STATUS_LABELS[player.status]}
                    </span>
                  </span>
                  <span className="btn-row">
                    <button
                      type="button"
                      className={`btn btn-sm ${isAlive ? 'btn-danger' : 'btn-primary'}`}
                      onClick={() => handleToggle(index)}
                      disabled={disabled}
                      title={
                        isAlive
                          ? `Éliminer ${player.name}`
                          : `Reprendre ${player.name}`
                      }
                    >
                      {isAlive ? 'Éliminer' : 'Reprendre'}
                    </button>
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => handleRemove(index)}
                      disabled={disabled}
                      title={`Supprimer ${player.name}`}
                      aria-label={`Supprimer ${player.name}`}
                    >
                      ✕
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        )}

        <form className="field-inline" onSubmit={handleAdd}>
          <label className="field-label" htmlFor="players-panel-new">
            Nouveau joueur
          </label>
          <input
            id="players-panel-new"
            className="input"
            type="text"
            value={newName}
            placeholder="Nom du joueur"
            onChange={(e) => setNewName(e.target.value)}
            disabled={disabled || atLimit}
            maxLength={40}
          />
          <button
            type="submit"
            className="btn btn-primary btn-sm"
            disabled={disabled || atLimit || newName.trim() === ''}
          >
            Ajouter
          </button>
        </form>

        {atLimit && (
          <p className="field-hint">
            Limite atteinte : {list.length} joueur{list.length > 1 ? 's' : ''} pour
            maxPlayers = {maxPlayers}.
          </p>
        )}
      </div>
    </section>
  );
}