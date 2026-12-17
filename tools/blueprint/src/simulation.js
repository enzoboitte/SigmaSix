import { defaults } from './match.js';

export function literal(value) {
  if (value === 'true' || value === 'false') return value === 'true';
  return typeof value === 'string' && value.trim() && Number.isFinite(Number(value))
    ? Number(value)
    : value;
}

function compare(left, op, right) {
  switch (op) {
    case '=':
      return String(left) === String(right);
    case '≠':
      return String(left) !== String(right);
    case '≥':
      return Number(left) >= Number(right);
    case '≤':
      return Number(left) <= Number(right);
    case '>':
      return Number(left) > Number(right);
    case '<':
      return Number(left) < Number(right);
    default:
      return false;
  }
}

// Virtual clock. A wait suspends only its branch, preserving the triggering player.
export class Match {
  constructor(bp) {
    this.bp = bp;
    this.rules = { ...defaults, ...bp.rules };
    this.round = 1;
    this.winners = [];
    this.intermission = false;
    this.state = this.rules.waiting;
    this.time = this.roundTime = this.remaining = this.serial = 0;
    this.days = 1;
    this.players = [];
    this.variables = Object.fromEntries((bp.variables ?? []).map((v) => [v.name, v.value]));
    this.queue = [];
    this.log = [];
    this.winner = '';
    this.trace = [];
  }
  get alive() {
    return this.players.filter((p) => p.hp > 0);
  }
  get active() {
    return ![this.rules.waiting, this.rules.starting, this.rules.finished].includes(this.state);
  }
  values(p) {
    return {
      ...this.variables,
      round: this.round,
      rounds: this.rules.rounds,
      wins: p?.wins ?? 0,
      state: this.state,
      players: this.players.length,
      playersAlive: this.alive.length,
      roundTime: this.roundTime,
      days: this.days,
      remaining: this.remaining,
      winner: this.winner,
      player: p?.name ?? '',
      kills: p?.kills ?? 0,
      deaths: p?.deaths ?? 0,
      score: p?.score ?? 0,
    };
  }
  format(text, player) {
    const values = this.values(player);
    return String(text).replace(/\{(\w+)\}/g, (token, k) =>
      Object.hasOwn(values, k) ? values[k] : token,
    );
  }
  note(text) {
    this.log.unshift(this.time + ' s · ' + text);
    this.log.length = Math.min(this.log.length, 100);
  }
  emit(event, actor, victim) {
    for (const n of this.bp.nodes) {
      if (event === 'start' ? n.type === 'start' : n.type === 'event' && n.event === event)
        this.schedule(n, { actor, victim, killCount: event === 'kill' ? actor.kills : undefined });
    }
  }
  schedule(node, ctx, index = 0, delay = 0) {
    if (this.queue.length >= 1000) throw Error('Trop de branches en attente.');
    this.queue.push({ node, ctx, index, at: this.time + delay });
  }
  transition(state) {
    if (state === this.state) return;
    this.state = state;
    this.note(state);
    this.emit('state');
  }
  endRound() {
    if (this.intermission || this.state === this.rules.finished) return;
    this.queue = [];
    for (const p of this.winners) p.wins++;
    this.emit('roundEnd', this.winners[0]);
    if (this.round >= this.rules.rounds) {
      if (this.rules.rounds > 1) {
        const best = Math.max(0, ...this.players.map((p) => p.wins));
        this.winner = this.players
          .filter((p) => best && p.wins === best)
          .map((p) => p.name)
          .join(', ');
      }
      this.transition(this.rules.finished);
    } else {
      this.intermission = true;
      this.remaining = this.rules.intermission;
      this.transition(this.rules.starting);
    }
  }
  lobby() {
    if (this.intermission) {
      if (this.remaining) return;
      this.intermission = false;
      this.round++;
      this.roundTime = 0;
      this.queue = [];
      this.winner = '';
      this.winners = [];
      this.lastKiller = null;
      for (const p of this.players) Object.assign(p, { hp: 100, zones: {}, locked: false });
      this.transition(this.rules.playing);
      this.emit('roundStart');
      return;
    }
    const r = this.rules;
    if (this.active || this.state === r.finished) return;
    if (this.players.length < r.min) {
      this.remaining = 0;
      this.transition(r.waiting);
      return;
    }
    const starting = this.state === r.starting;
    if (!starting) this.remaining = r.delay;
    if (this.players.length >= r.fastAt) this.remaining = Math.min(this.remaining, r.fastDelay);
    if (!this.remaining) {
      this.transition(r.playing);
      this.emit('start');
      this.emit('roundStart');
    } else if (!starting) {
      this.transition(r.starting);
      this.emit('countdown');
    }
  }
  join() {
    if (this.players.length >= this.rules.max || this.state === this.rules.finished) return;
    const p = {
      name: 'J' + ++this.serial,
      wins: 0,
      locked: false,
      hp: 100,
      score: 0,
      kills: 0,
      deaths: 0,
      x: null,
      y: null,
      zones: {},
      hud: {},
      items: {},
    };
    this.players.push(p);
    this.emit('join', p);
    this.lobby();
    this.run();
    return p;
  }
  leave(p) {
    const before = this.alive.length;
    this.players = this.players.filter((x) => x !== p);
    this.emit('leave', p);
    this.survivor(before);
    this.lobby();
    this.run();
  }
  survivor(before) {
    if (this.active && before > 1 && this.alive.length === 1) this.emit('survivor', this.alive[0]);
  }
  damage(p, amount, killer) {
    if (!p?.hp || !this.active) return;
    const before = this.alive.length;
    p.hp = Math.max(0, p.hp - amount);
    if (p.hp) return;
    p.deaths++;
    p.zones = {};
    if (killer && killer !== p) {
      killer.kills++;
      this.lastKiller = killer;
      this.note(killer.name + ' élimine ' + p.name);
      this.emit('kill', killer, p);
    }
    this.emit('death', p, p);
    this.survivor(before);
  }
  move(p, x, y) {
    if (p.locked) return;
    p.x = x;
    p.y = y;
    for (const node of this.bp.nodes) {
      if (node.type !== 'event' || node.event !== 'zone') continue;
      const z = node.zone;
      if (x == null || Math.hypot(x - z.x, y - z.y) > z.radius) delete p.zones[node.id];
    }
  }
  tick(seconds = 1) {
    const path = new Set();
    for (let i = 0; i < seconds && this.state !== this.rules.finished; i++) {
      this.time++;
      if (this.active) {
        this.roundTime++;
        this.emit('tick');
        for (const n of this.bp.nodes) {
          if (n.type !== 'event' || n.event !== 'zone') continue;
          const z = n.zone;
          for (const p of this.alive) {
            if (p.x == null || Math.hypot(p.x - z.x, p.y - z.y) > z.radius) continue;
            p.zones[n.id] = (p.zones[n.id] ?? 0) + 1;
            if (p.zones[n.id] === z.seconds) this.schedule(n, { actor: p });
          }
        }
      } else if (this.state === this.rules.starting) {
        this.remaining--;
        this.lobby();
      }
      this.run();
      if (this.active && this.rules.duration && this.roundTime >= this.rules.duration) {
        this.endRound();
        this.run();
      }
      for (const id of this.trace) path.add(id);
    }
    this.trace = [...path];
  }
  targets(target, ctx, amount) {
    switch (target) {
      case 'actor':
        return [ctx.actor].filter(Boolean);
      case 'victim':
        return [ctx.victim].filter(Boolean);
      case 'alive':
        return this.alive;
      case 'dead':
        return this.players.filter((p) => !p.hp);
      case 'leader':
        return [...this.players].sort((a, b) => b.score - a.score).slice(0, 1);
      case 'lastKiller':
        return [this.lastKiller].filter(Boolean);
      case 'random': {
        const pool = [...this.players],
          picked = [];
        while (pool.length && picked.length < amount)
          picked.push(...pool.splice(Math.floor(Math.random() * pool.length), 1));
        return picked;
      }
      default:
        return this.players;
    }
  }
  action(a, ctx) {
    const count = ['revivePlayer', 'killPlayer', 'eliminatePlayer'].includes(a.type) ? a.amount : 1;
    const targets = this.targets(a.target, ctx, count);
    switch (a.type) {
      case 'setVariable':
        this.variables[a.variable] = literal(a.value);
        return;
      case 'addVariable': {
        const sum = Number(this.variables[a.variable]) + Number(a.value);
        if (!Number.isFinite(sum)) throw Error('Variable non numérique — ' + a.variable);
        this.variables[a.variable] = sum;
        return;
      }
      case 'setGameState':
        this.transition(a.state);
        return;
      case 'advanceDay':
        this.days += a.amount;
        return;
      case 'declareWinner':
        this.winners = targets;
        this.winner = targets.map((p) => p.name).join(', ');
        return;
      case 'broadcastMessage':
        this.note(this.format(a.message, ctx.actor));
        return;
    }
    for (const p of targets) {
      switch (a.type) {
        case 'lockMovement':
        case 'unlockMovement':
          p.locked = a.type === 'lockMovement';
          break;
        case 'teleport': {
          const pt = a.points[a.mode === 'fixed' ? 0 : Math.floor(Math.random() * a.points.length)];
          const angle = Math.random() * 2 * Math.PI;
          const radius = a.mode === 'radius' ? Math.sqrt(Math.random()) * a.radius : 0;
          p.x = pt.x + radius * Math.cos(angle);
          p.y = pt.y + radius * Math.sin(angle);
          p.zones = {};
          break;
        }
        case 'addScore':
          p.score += a.amount;
          break;
        case 'killPlayer':
        case 'eliminatePlayer':
          this.damage(p, 100, ctx.actor);
          break;
        case 'damagePlayer':
          this.damage(p, a.amount, ctx.actor);
          break;
        case 'healPlayer':
          if (p.hp) p.hp = Math.min(100, p.hp + a.amount);
          break;
        case 'revivePlayer':
          p.hp = 100;
          break;
        case 'giveItem':
        case 'removeItem':
          p.items[a.item] = Math.max(
            0,
            (p.items[a.item] || 0) + (a.type === 'giveItem' ? a.amount : -a.amount),
          );
          break;
        case 'showText':
          p.hud[a.element] = a.message || this.bp.ui.labels.find((l) => l.id === a.element).text;
          break;
        case 'hideText':
          delete p.hud[a.element];
          break;
      }
    }
  }
  condition(c, actor, killCount = actor?.kills) {
    const v = this.values(actor);
    const x = v[c.metric === 'variable' ? c.variable : c.metric];
    const main =
      c.metric === 'killsEvery'
        ? killCount > 0 && killCount % c.every === 0
        : c.metric === 'state'
          ? x === c.state
          : (c.min == null || x >= c.min) && (c.max == null || x <= c.max);
    const results = [
      main,
      ...(c.tests ?? []).map((t) => compare(v[t.key], t.op, this.format(t.value, actor))),
    ];
    return c.mode === 'any' ? results.some(Boolean) : results.every(Boolean);
  }
  run() {
    this.trace = [];
    for (;;) {
      const i = this.queue.findIndex((job) => job.at <= this.time);
      if (i < 0) return;
      if (this.trace.length >= 500)
        throw Error('Boucle détectée. Ajoutez une attente ou une condition de sortie.');
      const [{ node, ctx, index }] = this.queue.splice(i, 1);
      this.trace.push(node.id);
      if (node.type === 'end') {
        this.endRound();
        continue;
      }
      let branch = null;
      if (node.type === 'condition')
        branch = String(this.condition(node.condition, ctx.actor, ctx.killCount));
      this.note((node.label || node.id) + (branch ? (branch === 'true' ? ' · vrai' : ' · faux') : ''));
      if (node.type === 'action') {
        let paused = false;
        for (let j = index; j < node.actions.length; j++) {
          const a = node.actions[j];
          if (a.type === 'wait') {
            this.schedule(node, ctx, j + 1, a.amount);
            paused = true;
            break;
          }
          this.action(a, ctx);
        }
        if (paused) continue;
      }
      for (const e of this.bp.edges) {
        if (e.from === node.id && (e.label ?? null) === branch)
          this.schedule(
            this.bp.nodes.find((n) => n.id === e.to),
            ctx,
          );
      }
    }
  }
}
