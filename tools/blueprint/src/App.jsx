/**
 * App.jsx — Composant racine du blueprint de round.
 *
 * Assemble les trois panneaux (StateFlow, PlayersPanel, YamlPanel) autour
 * d'un état de partie géré par useReducer :
 *  - la machine d'états (Menu -> Jeu -> Fin de Round -> Résultat),
 *  - le round courant (synchronisé avec le panneau YAML),
 *  - les statuts des joueurs (persistés entre les rendus, hors YAML),
 *  - la logique de victoire « dernier survivant gagne le round ».
 */

import React, { useReducer, useMemo } from 'react';
import StateFlow from './components/StateFlow.jsx';
import PlayersPanel, { PLAYER_STATUS } from './components/PlayersPanel.jsx';
import YamlPanel from './components/YamlPanel.jsx';
import { STATES, canTransition } from './state.js';
import { createDefaultRound, normalizeRound, LIMITS } from './schema.js';

/**
 * État initial de l'application.
 *
 * @returns {{game: string, round: object, playerStatuses: Object<string, string>, winner: string|null, errors: string[]}}
 */
function createInitialState() {
  return {
    game: STATES.MENU,
    round: createDefaultRound(),
    playerStatuses: {},
    winner: null,
    errors: [],
  };
}

/**
 * Reducer principal : gère les transitions d'état, le round, les joueurs
 * et les erreurs de validation YAML.
 *
 * @param {object} state - État courant.
 * @param {{type: string, [key: string]: any}} action - Action à appliquer.
 * @returns {object} Nouvel état (ou l'état inchangé si l'action est refusée).
 */
function reducer(state, action) {
  switch (action.type) {
    case 'TRANSITION': {
      // Transition interdite par la machine d'états : état inchangé.
      if (!canTransition(state.game, action.target)) {
        return state;
      }
      const next = { ...state, game: action.target };
      // Un nouveau départ repart toujours d'une partie sans vainqueur.
      if (action.target === STATES.PLAYING) {
        next.winner = null;
      }
      if (action.target === STATES.MENU) {
        next.winner = null;
        next.playerStatuses = {};
      }
      return next;
    }

    case 'SET_ROUND': {
      return { ...state, round: normalizeRound(action.round) };
    }

    case 'SET_PLAYERS': {
      // players : {name, status}[] renvoyé par PlayersPanel.
      const players = action.players;
      const names = players.map((p) => p.name);
      const playerStatuses = {};
      for (const p of players) {
        playerStatuses[p.name] = p.status;
      }

      const next = {
        ...state,
        round: { ...state.round, players: names },
        playerStatuses,
      };

      // Logique de victoire : dernier survivant gagne le round.
      if (state.game === STATES.PLAYING) {
        const alive = players.filter((p) => p.status === PLAYER_STATUS.ALIVE);
        if (players.length >= 2 && alive.length === 1) {
          next.game = STATES.ROUND_END;
          next.winner = alive[0].name;
        }
      }
      return next;
    }

    case 'SET_ERRORS': {
      return { ...state, errors: action.errors };
    }

    default:
      return state;
  }
}

/**
 * Composant racine : barre de titre, flux d'états, panneau joueurs et
 * panneau YAML, plus l'encadré du vainqueur en fin de round.
 *
 * @returns {JSX.Element}
 */
export default function App() {
  const [state, dispatch] = useReducer(reducer, undefined, createInitialState);

  /** Liste des joueurs dérivée : noms du round + statuts persistés. */
  const playersList = useMemo(
    () =>
      state.round.players.map((name) => ({
        name,
        status: state.playerStatuses[name] || PLAYER_STATUS.ALIVE,
      })),
    [state.round.players, state.playerStatuses],
  );

  const showWinner =
    state.game === STATES.ROUND_END || state.game === STATES.RESULTS;

  return (
    <div className="app">
      <header className="app-header">
        <h1>SigmaSix — Round Blueprint</h1>
        <span className="badge badge-playing">{state.game}</span>
      </header>

      <main className="app-main">
        <div className="app-column">
          <StateFlow
            current={state.game}
            onTransition={(target) => dispatch({ type: 'TRANSITION', target })}
          />
          <PlayersPanel
            players={playersList}
            onChange={(players) => dispatch({ type: 'SET_PLAYERS', players })}
            maxPlayers={LIMITS.maxPlayers.max}
            disabled={state.game !== STATES.PLAYING}
          />
        </div>

        <div className="app-column">
          <YamlPanel
            round={state.round}
            onRoundChange={(round) => dispatch({ type: 'SET_ROUND', round })}
            onErrorsChange={(errors) => dispatch({ type: 'SET_ERRORS', errors })}
            disabled={false}
          />
        </div>
      </main>

      {showWinner && (
        <section className="card">
          <div className="card-header">
            <h2>Résultat du round</h2>
          </div>
          <div className="card-body">
            {state.winner ? (
              <p className="message">Vainqueur : {state.winner}</p>
            ) : (
              <p className="message">Aucun vainqueur</p>
            )}
          </div>
        </section>
      )}
    </div>
  );
}