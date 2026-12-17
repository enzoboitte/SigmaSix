import { parse } from './yaml.js';

export const EVENTS = {
  roundStart: 'Début de manche',
  roundEnd: 'Fin de manche',
  join: 'Arrivée d’un joueur',
  leave: 'Départ d’un joueur',
  countdown: 'Décompte lancé',
  kill: 'Élimination',
  death: 'Mort du joueur',
  teamSurvivor: 'Dernière équipe en vie',
  survivor: 'Dernier survivant',
  zone: 'Zone occupée',
  tick: 'Chaque seconde',
  state: 'Changement d’état',
};
export const METRICS = {
  team: 'Équipe',
  teamScore: 'Score de l’équipe',
  teamWins: 'Victoires de l’équipe',
  teamsAlive: 'Équipes en vie',
  round: 'Manche',
  rounds: 'Nombre de manches',
  wins: 'Manches gagnées',
  kills: 'Éliminations',
  deaths: 'Morts',
  score: 'Score',
  players: 'Joueurs connectés',
  playersAlive: 'Joueurs en vie',
  roundTime: 'Temps de jeu',
  days: 'Jours',
  state: 'État',
  remaining: 'Décompte',
  player: 'Joueur',
  winner: 'Vainqueur',
};
export const OPS = ['=', '≠', '≥', '>', '≤', '<'];
export const CONNECTION_LIMIT = 16;
export const defaults = {
  restart: 10,
  rounds: 1,
  duration: 0,
  intermission: 5,
  min: 2,
  max: 8,
  delay: 30,
  fastAt: 7,
  fastDelay: 5,
  waiting: 'waiting',
  starting: 'starting',
  playing: 'playing',
  finished: 'finished',
};
export const zoneDefaults = { name: 'Drapeau', x: 400, y: 300, radius: 50, seconds: 5 };
export function readScreen(text, file) {
  const doc = parse(text);
  const labels = [];
  function visit(el) {
    if (el.Type === 'Label' && el.Id != null && String(el.Id).trim()) {
      const id = String(el.Id);
      if (labels.some((l) => l.id === id)) throw Error('Id en double — ' + id);
      labels.push({ id, text: String(el.Text ?? '') });
    }
    el.Children?.forEach(visit);
  }
  for (const [type, value] of Object.entries(doc ?? {})) {
    if (type === 'Elements') value.forEach(visit);
    else if (!['Screen', 'Styles', 'Theme'].includes(type)) visit({ Type: type, ...value });
  }
  if (!labels.length) throw Error('Ajoutez un Label avec un Id dans UI Editor.');
  if (new TextEncoder().encode(text).length > 262144)
    throw Error('Écran trop volumineux (256 Kio maximum).');
  return { file, labels, source: text };
}

export function template(mode = 'battle') {
  const capture = mode === 'capture';
  const bp = {
    version: 1,
    name: capture ? 'Capture de zone' : 'Battle royale',
    rules: { ...defaults },
    variables: [{ name: 'bonus', value: 0 }],
    nodes: [],
    edges: [],
  };
  function row(y, ...nodes) {
    nodes.forEach((node, i) => {
      bp.nodes.push({ ...node, position: { x: 295 * i, y } });
      if (i) {
        const prev = nodes[i - 1];
        bp.edges.push({ from: prev.id, to: node.id, label: prev.condition ? 'true' : null });
      }
    });
  }
  const action = (id, label, ...actions) => ({ id, type: 'action', label, actions });
  const event = (event, label) => ({ id: event, type: 'event', event, label });
  const message = (message) => ({ type: 'broadcastMessage', message });
  const win = action(
    'win',
    'Victoire',
    { type: 'declareWinner', target: 'actor' },
    message('{winner} remporte la manche !'),
  );
  const end = { id: 'end', type: 'end', label: 'Fin de manche' };
  const start = { id: 'start', type: 'start', label: 'Début de partie' };
  if (mode === 'empty') {
    bp.name = 'Nouveau mini-jeu';
    bp.variables = [];
    row(0, start);
    row(180, end);
    return bp;
  }
  row(0, start, action('welcome', 'Annonce', message('En jeu · {players} joueurs')));
  if (capture) {
    row(
      185,
      { ...event('zone', 'Tenir le drapeau'), zone: { ...zoneDefaults } },
      action(
        'points',
        'Capture réussie',
        { type: 'addScore', amount: 10, target: 'actor' },
        message('{player} · {score} points'),
      ),
    );
    row(
      390,
      {
        id: 'goal',
        type: 'condition',
        label: 'Objectif atteint ?',
        condition: { metric: 'score', min: 30, max: null },
      },
      win,
      end,
    );
    bp.edges.push({ from: 'points', to: 'goal', label: null });
  } else {
    row(
      185,
      event('kill', 'Joueur éliminé'),
      {
        id: 'streak',
        type: 'condition',
        label: 'Palier de kills',
        condition: { metric: 'killsEvery', every: 3, min: null, max: null },
      },
      action(
        'reward',
        'Prime',
        { type: 'addScore', target: 'actor', amount: 10 },
        { type: 'addVariable', variable: 'bonus', value: 1 },
        message('{player} · +10 points'),
      ),
    );
    row(390, event('survivor', 'Dernier en vie'), win, end);
  }
  return bp;
}
