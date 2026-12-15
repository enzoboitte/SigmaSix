/**
 * GraphCanvas.jsx — Canvas SVG interactif du graphe de mini-jeux, façon
 * « Blue Prince » : des cartes (nœuds) reliées par des flèches dont on suit
 * les libellés `true` / `false` pour savoir quelle issue emprunter.
 *
 * Rôle :
 * - rendre les nœuds du blueprint (positions, couleurs par type) ;
 * - rendre les arêtes avec leur libellé `true`/`false` (ou sans libellé) ;
 * - sélectionner un nœud (clic) ;
 * - créer un lien entre deux nœuds (« mode connexion » : clic sur un nœud
 *   source puis sur un nœud cible) ;
 * - supprimer un nœud (avec ses arêtes) ou une arête ;
 * - déplacer les nœuds à la souris (drag) ;
 * - zoomer / dézoomer / recentrer la vue.
 *
 * Le composant est contrôlé : il reçoit le blueprint (`nodes`, `edges`) et
 * notifie les interactions via `onSelectNode`, `onSelectEdge`, `onConnect`,
 * `onDeleteNode` et `onDeleteEdge`. Les positions des nœuds sont conservées
 * dans un état interne (clé : identifiant du nœud) : un nœud chargé sans
 * position reçoit une position en cascade, et les positions sont
 * réinitialisées quand le graphe est remplacé (`resetKey` change).
 *
 * Événements notifiés :
 * - `onSelectNode(node | null)` : sélection / désélection d'un nœud ;
 * - `onSelectEdge(edge | null)` : sélection / désélection d'une arête ;
 * - `onConnect(fromId, toId)` : lien créé entre deux nœuds ;
 * - `onDeleteNode(node)` : nœud supprimé (ses arêtes le sont aussi) ;
 * - `onDeleteEdge(edge)` : arête supprimée.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  NODE_TYPES,
  NODE_TYPE_LIST,
  EDGE_LABELS,
} from '../blueprintSchema.js';

/* ------------------------------------------------------------------ */
/* Géométrie et apparence                                              */
/* ------------------------------------------------------------------ */

/** Dimensions d'une carte (nœud) dans le plan du canvas. */
export const NODE_SIZE = Object.freeze({ width: 216, height: 64 });

/** Mise en page interne d'une carte (hauteur variable selon le contenu). */
const CARD = Object.freeze({
  headerHeight: 46, // bandeau type + titre + identifiant
  lineHeight: 17, // hauteur d'une ligne de détail (action / condition)
  padBottom: 10,
  maxActionLines: 4, // au-delà : ligne « +N »
  lineChars: 30, // longueur max d'une ligne de détail
});

/** Marge de sécurité autour du contenu pour le « recentrage ». */
const VIEW_PADDING = 60;


/** Décalage vertical des libellés d'arêtes par rapport à la courbe. */
const EDGE_LABEL_OFFSET = 12;

/** Palette « Blue Prince » : couleurs par type de nœud. */
export const NODE_COLORS = Object.freeze({
  [NODE_TYPES.START]: { fill: '#e7f2ea', stroke: '#2e7d5b', text: '#1d4d38' },
  [NODE_TYPES.CONDITION]: { fill: '#fbf3e0', stroke: '#b07d2a', text: '#6d4c14' },
  [NODE_TYPES.ACTION]: { fill: '#e9eef7', stroke: '#3d5a80', text: '#27405e' },
  [NODE_TYPES.END]: { fill: '#f6e9e9', stroke: '#a33d3d', text: '#6e2a2a' },
});

/** Libellés français des types de nœuds (légende). */
export const NODE_TYPE_LABELS = Object.freeze({
  [NODE_TYPES.START]: 'Début',
  [NODE_TYPES.CONDITION]: 'Condition',
  [NODE_TYPES.ACTION]: 'Action',
  [NODE_TYPES.END]: 'Fin',
});

/** Couleurs des arêtes selon leur libellé (vert = oui, rouge = non). */
const EDGE_TONES = Object.freeze({
  [EDGE_LABELS.TRUE]: { stroke: '#2e8b57', marker: 'gc-arrow-true' },
  [EDGE_LABELS.FALSE]: { stroke: '#c0392b', marker: 'gc-arrow-false' },
  none: { stroke: '#5c6470', marker: 'gc-arrow' },
});

/** Libellés français des libellés d'arêtes. */
export const EDGE_LABEL_TEXT = Object.freeze({
  [EDGE_LABELS.TRUE]: 'oui',
  [EDGE_LABELS.FALSE]: 'non',
});

/**
 * Renvoie la palette d'un type de nœud (repli : type `action`).
 * @param {string} type type de nœud
 * @returns {{fill: string, stroke: string, text: string}}
 */
export function nodeColors(type) {
  return NODE_COLORS[type] || NODE_COLORS[NODE_TYPES.ACTION];
}

/**
 * Tronque un texte pour qu'il tienne dans la carte.
 * @param {string} text texte d'origine
 * @param {number} max longueur maximale (caractères)
 * @returns {string} texte tronqué (suffixe « … » si coupé)
 */
function truncate(text, max) {
  const value = String(text ?? '');
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
}

/** Libellés français des cibles d'action. */
const TARGET_TEXT = Object.freeze({
  random: 'au hasard',
  all: 'tous',
  alive: 'vivants',
  dead: 'morts',
  lastKiller: 'dernier tueur',
  leader: 'meneur',
});

/** Libellés français des métriques de condition. */
const METRIC_TEXT = Object.freeze({
  kills: 'kills',
  deaths: 'morts',
  days: 'jours',
  playersAlive: 'vivants',
  score: 'score',
  roundTime: 'temps',
});

const targetText = (t) => TARGET_TEXT[t] || t || 'au hasard';

/**
 * Résumé court (français) d'une action.
 * @param {object|string} action action `{ type, amount, target, item, state, message }`
 * @returns {string}
 */
export function actionSummary(action) {
  const a = typeof action === 'string' ? { type: action } : action || {};
  const n = Number.isFinite(Number(a.amount)) && a.amount !== '' && a.amount != null ? Number(a.amount) : 1;
  const tgt = targetText(a.target);
  switch (a.type) {
    case 'killPlayer': return `Tuer ${n} (${tgt})`;
    case 'eliminatePlayer': return `Éliminer ${n} (${tgt})`;
    case 'revivePlayer': return `Ressusciter ${n} (${tgt})`;
    case 'healPlayer': return `Soigner ${tgt} +${n}`;
    case 'damagePlayer': return `Blesser ${tgt} −${n}`;
    case 'advanceDay': return `Avancer de ${n} jour${n > 1 ? 's' : ''}`;
    case 'giveItem': return `Donner ${n}× ${a.item || 'objet'} → ${tgt}`;
    case 'removeItem': return `Retirer ${n}× ${a.item || 'objet'} → ${tgt}`;
    case 'addScore': return `Score +${n} → ${tgt}`;
    case 'setGameState': return `État → ${a.state || '?'}`;
    case 'declareWinner': return `Vainqueur : ${tgt}`;
    case 'wait': return `Attendre ${n} s`;
    case 'broadcastMessage': return a.message ? `Message « ${a.message} »` : 'Message (vide)';
    default: return String(a.type || 'action ?');
  }
}

/**
 * Résumé d'une condition sur une ligne (ex. « kills ≥ 1 », « 1 ≤ jours ≤ 5 »).
 * @param {object} cond condition `{ metric, min, max }`
 * @returns {string}
 */
export function conditionSummary(cond) {
  if (!cond) return 'condition ?';
  const m = METRIC_TEXT[cond.metric] || cond.metric || '?';
  const has = (v) => v !== null && v !== undefined && v !== '' && Number.isFinite(Number(v));
  const hasMin = has(cond.min);
  const hasMax = has(cond.max);
  if (hasMin && hasMax) return `${cond.min} ≤ ${m} ≤ ${cond.max}`;
  if (hasMin) return `${m} ≥ ${cond.min}`;
  if (hasMax) return `${m} ≤ ${cond.max}`;
  return `${m} (toujours vrai)`;
}

/**
 * Lignes de détail affichées sous le titre d'une carte.
 * @param {object} node nœud
 * @returns {{text: string, muted?: boolean}[]}
 */
export function nodeDetailLines(node) {
  if (node?.type === NODE_TYPES.CONDITION) {
    return [{ text: conditionSummary(node.condition) }];
  }
  if (node?.type === NODE_TYPES.ACTION) {
    let list = Array.isArray(node.actions) ? node.actions : [];
    if (!list.length && node.action) list = [node.action];
    if (!list.length) return [{ text: 'aucune action', muted: true }];
    const max = CARD.maxActionLines;
    const shown = list.slice(0, max);
    const lines = shown.map((a, i) => ({
      text: `${i + 1}. ${actionSummary(a)}`,
    }));
    if (list.length > max) {
      lines.push({ text: `+${list.length - shown.length} autre(s) action(s)`, muted: true });
    }
    return lines;
  }
  return [];
}

/**
 * Hauteur d'une carte selon son contenu.
 * @param {object} node nœud
 * @returns {number}
 */
export function nodeHeight(node) {
  const lines = nodeDetailLines(node).length;
  if (!lines) return NODE_SIZE.height;
  return CARD.headerHeight + lines * CARD.lineHeight + CARD.padBottom;
}

/**
 * Position de repli en cascade pour un nœud sans position connue.
 * @param {number} index indice du nœud dans la liste
 * @returns {{x: number, y: number}}
 */
function cascadePosition(index) {
  return {
    x: 60 + (index % 4) * (NODE_SIZE.width + 48),
    y: 60 + Math.floor(index / 4) * (NODE_SIZE.height + 110),
  };
}

/**
 * Clé stable d'une arête (sert de clé React et d'identifiant de sélection).
 * @param {object} edge arête `{ from, to, label }`
 * @returns {string}
 */
export function edgeKey(edge) {
  return `${edge.from}→${edge.to}:${edge.label ?? ''}`;
}

/* ------------------------------------------------------------------ */
/* Géométrie des arêtes                                                */
/* ------------------------------------------------------------------ */

/**
 * Point d'ancrage d'une arête sur le bord de la carte, dans la direction
 * `target` (intersection du segment centre -> cible avec le rectangle).
 *
 * @param {{x: number, y: number}} center centre de la carte
 * @param {{x: number, y: number}} target point visé
 * @param {number} w largeur de la carte
 * @param {number} h hauteur de la carte
 * @returns {{x: number, y: number}} point d'ancrage sur le bord
 */
function anchorPoint(center, target, w, h) {
  const dx = target.x - center.x;
  const dy = target.y - center.y;
  if (dx === 0 && dy === 0) return { ...center };
  const sx = dx !== 0 ? (w / 2) / Math.abs(dx) : Infinity;
  const sy = dy !== 0 ? (h / 2) / Math.abs(dy) : Infinity;
  const s = Math.min(sx, sy, 1);
  return { x: center.x + dx * s, y: center.y + dy * s };
}

/**
 * Géométrie d'une arête : ancrages sur les bords des cartes, point de
 * contrôle quadratique (arête courbe) et point médian (placement du
 * libellé). Les arêtes parallèles dans les deux sens sont légèrement
 * écartées pour rester lisibles.
 *
 * @param {object} edge arête `{ from, to, label }`
 * @param {Map<string, {x: number, y: number}>} positions positions des nœuds
 * @param {number} w largeur d'une carte
 * @param {number} h hauteur par défaut d'une carte
 * @param {Map<string, number>} [heights] hauteur réelle de chaque carte (id)
 * @returns {{path: string, mid: {x: number, y: number}}|null} `null` si un
 *   nœud est introuvable
 */
export function edgeGeometry(
  edge,
  positions,
  w = NODE_SIZE.width,
  h = NODE_SIZE.height,
  heights = null,
) {
  const from = positions.get(edge.from);
  const to = positions.get(edge.to);
  if (!from || !to) return null;

  // Écart latéral pour les paires A→B / B→A (arêtes parallèles).
  const reverse = positions.get(edge.to);
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const len = Math.hypot(dx, dy) || 1;
  const parallel = reverse && edge.from < edge.to ? 10 : 0;
  const px = (-dy / len) * parallel;
  const py = (dx / len) * parallel;

  const hFrom = heights?.get(edge.from) ?? h;
  const hTo = heights?.get(edge.to) ?? h;
  const fromCenter = { x: from.x + w / 2 + px, y: from.y + hFrom / 2 + py };
  const toCenter = { x: to.x + w / 2 + px, y: to.y + hTo / 2 + py };

  const start = anchorPoint(fromCenter, toCenter, w, hFrom);
  const end = anchorPoint(toCenter, fromCenter, w, hTo);

  // Point de contrôle : léger arc perpendiculaire à la direction de l'arête.
  const midX = (start.x + end.x) / 2;
  const midY = (start.y + end.y) / 2;
  const curve = Math.min(28, len * 0.12);
  const ctrl = { x: midX + (-dy / len) * curve, y: midY + (dx / len) * curve };

  // Point médian de la courbe quadratique (t = 0.5) : placement du libellé.
  const labelPoint = {
    x: 0.25 * start.x + 0.5 * ctrl.x + 0.25 * end.x,
    y: 0.25 * start.y + 0.5 * ctrl.y + 0.25 * end.y,
  };

  return {
    path: `M ${start.x} ${start.y} Q ${ctrl.x} ${ctrl.y} ${end.x} ${end.y}`,
    mid: labelPoint,
  };
}

/* ------------------------------------------------------------------ */
/* Sous-composants SVG                                                 */
/* ------------------------------------------------------------------ */

/**
 * Flèche (marqueur) d'une arête, définie une fois par libellé.
 * @param {string} id identifiant du marqueur
 * @param {string} color couleur du marqueur
 * @returns {JSX.Element}
 */
function ArrowMarker({ id, color }) {
  return (
    <marker
      id={id}
      viewBox="0 0 10 10"
      refX="9"
      refY="5"
      markerWidth="7"
      markerHeight="7"
      orient="auto-start-reverse"
    >
      <path d="M 0 0 L 10 5 L 0 10 z" fill={color} />
    </marker>
  );
}

/**
 * Carte (nœud) du graphe : rectangle arrondi coloré par type, libellé,
 * identifiant et poignée de connexion.
 *
 * @param {object} props
 * @param {object} props.node nœud `{ id, type, label }`
 * @param {{x: number, y: number}} props.position position du coin haut-gauche
 * @param {boolean} props.selected nœud sélectionné
 * @param {boolean} props.connectSource nœud source d'une connexion en cours
 * @param {boolean} props.connectTarget nœud cible d'une connexion en cours
 * @param {(event: React.PointerEvent) => void} props.onPointerDown début du drag
 * @param {() => void} props.onClick clic (sélection ou connexion)
 * @param {() => void} props.onDoubleClick double-clic (suppression)
 * @returns {JSX.Element}
 */
function NodeCard({
  node,
  position,
  selected,
  connectSource,
  connectTarget,
  onPointerDown,
  onClick,
  onDoubleClick,
}) {
  const colors = nodeColors(node.type);
  const w = NODE_SIZE.width;
  const lines = nodeDetailLines(node);
  const h = nodeHeight(node);
  const compact = lines.length === 0;
  const typeLabel = (NODE_TYPE_LABELS[node.type] || node.type || '').toUpperCase();
  const label = truncate(node.label || node.id || node.type, 26);
  const sub = truncate(node.id, 18);

  return (
    <g
      className={`gc-node${selected ? ' is-selected' : ''}${
        connectSource ? ' is-connect-source' : ''
      }${connectTarget ? ' is-connect-target' : ''}`}
      transform={`translate(${position.x}, ${position.y})`}
      onPointerDown={onPointerDown}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      role="button"
      tabIndex={0}
      aria-label={`Nœud ${node.id} (${NODE_TYPE_LABELS[node.type] || node.type})`}
    >
      <rect
        className="gc-node-box"
        width={w}
        height={h}
        rx={10}
        fill="#ffffff"
        stroke={colors.stroke}
        strokeWidth={selected || connectSource ? 2.5 : 1.5}
      />
      {/* Bandeau coloré du type (en-tête de la carte). */}
      <path
        d={`M 0 10 Q 0 0 10 0 L ${w - 10} 0 Q ${w} 0 ${w} 10 L ${w} ${compact ? h - 10 : 40} ${
          compact ? `Q ${w} ${h} ${w - 10} ${h} L 10 ${h} Q 0 ${h} 0 ${h - 10}` : `L 0 40`
        } Z`}
        fill={colors.fill}
        pointerEvents="none"
      />
      <rect x={0} y={0} width={5} height={h} rx={2.5} fill={colors.stroke} pointerEvents="none" />
      <text
        className="gc-node-type"
        x={14}
        y={compact ? 20 : 15}
        fill={colors.stroke}
        fontSize={9}
        fontWeight={700}
        letterSpacing="0.08em"
      >
        {typeLabel}
      </text>
      <text
        className="gc-node-id"
        x={w - 12}
        y={compact ? 20 : 15}
        textAnchor="end"
        fill={colors.text}
        opacity={0.6}
        fontSize={9}
      >
        {sub}
      </text>
      <text
        className="gc-node-label"
        x={14}
        y={compact ? 44 : 33}
        fill={colors.text}
        fontSize={13}
        fontWeight={600}
      >
        <title>{node.label || node.id}</title>
        {label}
      </text>
      {lines.map((line, i) => (
        <text
          key={i}
          className="gc-node-line"
          x={14}
          y={CARD.headerHeight + 8 + i * CARD.lineHeight}
          fill={line.muted ? '#7a828c' : '#2b3440'}
          fontSize={11}
          fontStyle={line.muted ? 'italic' : 'normal'}
        >
          <title>{line.text}</title>
          {truncate(line.text, CARD.lineChars)}
        </text>
      ))}
      {/* Poignée de connexion (cercle à droite de la carte). */}
      <circle
        className="gc-node-port"
        cx={w}
        cy={h / 2}
        r={7}
        fill={colors.stroke}
        stroke="#ffffff"
        strokeWidth={2}
      />
    </g>
  );
}

/**
 * Arête du graphe : courbe avec flèche, libellé `true`/`false` et zone de
 * clic élargie pour la sélection/suppression.
 *
 * @param {object} props
 * @param {object} props.edge arête `{ from, to, label }`
 * @param {{path: string, mid: {x: number, y: number}}} props.geometry
 *   géométrie pré-calculée
 * @param {boolean} props.selected arête sélectionnée
 * @param {() => void} props.onClick clic (sélection)
 * @param {() => void} props.onDoubleClick double-clic (suppression)
 * @returns {JSX.Element|null} `null` si la géométrie est introuvable
 */
function EdgePath({ edge, geometry, selected, onClick, onDoubleClick }) {
  if (!geometry) return null;
  const { path, mid } = geometry;
  const label = edge.label ? EDGE_LABEL_TEXT[edge.label] || edge.label : null;
  const tone = EDGE_TONES[edge.label] || EDGE_TONES.none;
  const color = selected ? '#1f2a37' : tone.stroke;
  const markerId = selected ? 'gc-arrow-sel' : tone.marker;

  return (
    <g
      className={`gc-edge${selected ? ' is-selected' : ''}`}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      role="button"
      tabIndex={0}
      aria-label={`Arête de ${edge.from} vers ${edge.to}${
        edge.label ? ` (${edge.label})` : ''
      }`}
    >
      {/* Zone de clic élargie (invisible) pour faciliter la sélection. */}
      <path d={path} fill="none" stroke="transparent" strokeWidth={14} />
      <path
        d={path}
        fill="none"
        stroke={color}
        strokeWidth={selected ? 3 : 2}
        markerEnd={`url(#${markerId})`}
      />
      {label && (
        <g className="gc-edge-label" transform={`translate(${mid.x}, ${mid.y - EDGE_LABEL_OFFSET})`}>
          <rect
            x={-18}
            y={-11}
            width={36}
            height={20}
            rx={10}
            fill={tone.stroke}
            stroke="#ffffff"
            strokeWidth={1.5}
          />
          <text
            x={0}
            y={4}
            textAnchor="middle"
            fill="#ffffff"
            fontSize={11}
            fontWeight={700}
          >
            {label}
          </text>
        </g>
      )}
    </g>
  );
}

/* ------------------------------------------------------------------ */
/* Composant principal                                                 */
/* ------------------------------------------------------------------ */

/**
 * Canvas SVG du graphe de mini-jeux.
 *
 * @param {object} props
 * @param {object} props.blueprint blueprint courant `{ nodes, edges }`
 * @param {(node: object|null) => void} [props.onSelectNode] sélection d'un
 *   nœud (`null` quand la sélection est levée)
 * @param {(edge: object|null) => void} [props.onSelectEdge] sélection d'une
 *   arête (`null` quand la sélection est levée)
 * @param {(fromId: string, toId: string) => void} [props.onConnect] lien créé
 *   entre deux nœuds (mode connexion)
 * @param {(node: object) => void} [props.onDeleteNode] nœud supprimé
 * @param {(edge: object) => void} [props.onDeleteEdge] arête supprimée
 * @param {string} [props.resetKey] quand cette clé change, les positions des
 *   nœuds sont réinitialisées (nouveau graphe chargé)
 * @param {boolean} [props.disabled] canvas en lecture seule
 * @returns {JSX.Element}
 */
export default function GraphCanvas({
  blueprint,
  onSelectNode,
  onSelectEdge,
  onConnect,
  onDeleteNode,
  onDeleteEdge,
  resetKey = '',
  disabled = false,
}) {
  const nodes = useMemo(
    () => (Array.isArray(blueprint?.nodes) ? blueprint.nodes : []),
    [blueprint],
  );
  const edges = useMemo(
    () => (Array.isArray(blueprint?.edges) ? blueprint.edges : []),
    [blueprint],
  );

  /* ---------------------------------------------------------------- */
  /* Positions des nœuds (état interne, clé : id)                      */
  /* ---------------------------------------------------------------- */

  const [positions, setPositions] = useState(() => new Map());
  const [selectedNodeId, setSelectedNodeId] = useState(null);
  const [selectedEdgeKey, setSelectedEdgeKey] = useState(null);
  const [connectSourceId, setConnectSourceId] = useState(null);
  const [cursor, setCursor] = useState(null); // position du curseur (mode connexion)
  const [view, setView] = useState({ x: 0, y: 0, scale: 1 });

  const svgRef = useRef(null);
  const dragRef = useRef(null); // { id, offsetX, offsetY, moved }
  const panRef = useRef(null); // { startX, startY, viewX, viewY, moved }

  // Réinitialise les positions quand le graphe est remplacé.
  useEffect(() => {
    setPositions(new Map());
    setSelectedNodeId(null);
    setSelectedEdgeKey(null);
    setConnectSourceId(null);
    setCursor(null);
  }, [resetKey]);

  // Position effective d'un nœud : celle mémorisée, sinon une position en
  // cascade déterministe (stable entre les rendus).
  const positionOf = useCallback(
    (node, index) => {
      const stored = positions.get(node.id);
      if (stored) return stored;
      return cascadePosition(index);
    },
    [positions],
  );

  /** Map id -> hauteur de carte (dépend du contenu). */
  const nodeHeights = useMemo(() => {
    const map = new Map();
    for (const node of nodes) map.set(node.id, nodeHeight(node));
    return map;
  }, [nodes]);

  /** Map id -> position pour tous les nœuds (mémoïsée). */
  const nodePositions = useMemo(() => {
    const map = new Map();
    nodes.forEach((node, index) => {
      map.set(node.id, positionOf(node, index));
    });
    return map;
  }, [nodes, positionOf]);

  /* ---------------------------------------------------------------- */
  /* Conversion écran -> plan du canvas                                */
  /* ---------------------------------------------------------------- */

  /**
   * Convertit un événement pointeur en coordonnées du plan du canvas
   * (en tenant compte du pan et du zoom).
   * @param {React.PointerEvent|React.MouseEvent} event
   * @returns {{x: number, y: number}}
   */
  const toCanvasPoint = useCallback((event) => {
    const svg = svgRef.current;
    if (!svg) return { x: 0, y: 0 };
    const rect = svg.getBoundingClientRect();
    return {
      x: (event.clientX - rect.left - view.x) / view.scale,
      y: (event.clientY - rect.top - view.y) / view.scale,
    };
  }, [view]);

  /* ---------------------------------------------------------------- */
  /* Drag des nœuds                                                    */
  /* ---------------------------------------------------------------- */

  const handleNodePointerDown = useCallback(
    (node, event) => {
      if (disabled || event.button !== 0) return;
      event.stopPropagation();
      const point = toCanvasPoint(event);
      const pos = nodePositions.get(node.id) || cascadePosition(0);
      dragRef.current = {
        id: node.id,
        offsetX: point.x - pos.x,
        offsetY: point.y - pos.y,
        moved: false,
      };
      event.currentTarget.setPointerCapture?.(event.pointerId);
    },
    [disabled, toCanvasPoint, nodePositions],
  );

  const handlePointerMove = useCallback(
    (event) => {
      if (dragRef.current) {
        const point = toCanvasPoint(event);
        const { id, offsetX, offsetY } = dragRef.current;
        dragRef.current.moved = true;
        setPositions((prev) => {
          const next = new Map(prev);
          next.set(id, { x: point.x - offsetX, y: point.y - offsetY });
          return next;
        });
        return;
      }
      if (panRef.current) {
        const { startX, startY, viewX, viewY } = panRef.current;
        panRef.current.moved = true;
        setView((prev) => ({
          ...prev,
          x: viewX + (event.clientX - startX),
          y: viewY + (event.clientY - startY),
        }));
        return;
      }
      if (connectSourceId) {
        setCursor(toCanvasPoint(event));
      }
    },
    [toCanvasPoint, connectSourceId],
  );

  const handlePointerUp = useCallback(() => {
    dragRef.current = null;
    panRef.current = null;
  }, []);

  /* ---------------------------------------------------------------- */
  /* Pan (fond du canvas)                                              */
  /* ---------------------------------------------------------------- */

  const handleBackgroundPointerDown = useCallback(
    (event) => {
      if (event.button !== 0) return;
      panRef.current = {
        startX: event.clientX,
        startY: event.clientY,
        viewX: view.x,
        viewY: view.y,
        moved: false,
      };
      event.currentTarget.setPointerCapture?.(event.pointerId);
    },
    [view],
  );

  /* ---------------------------------------------------------------- */
  /* Sélection, connexion, suppression                                 */
  /* ---------------------------------------------------------------- */

  /** Clic sur un nœud : sélection, ou création de lien en mode connexion. */
  const handleNodeClick = useCallback(
    (node, event) => {
      if (disabled) return;
      event.stopPropagation();
      // Un drag vient de se terminer : on ne traite pas le clic.
      if (dragRef.current?.moved) return;

      if (connectSourceId && connectSourceId !== node.id) {
        // Mode connexion : second clic => création du lien.
        const from = connectSourceId;
        setConnectSourceId(null);
        setCursor(null);
        if (typeof onConnect === 'function') onConnect(from, node.id);
        return;
      }

      setSelectedNodeId(node.id);
      setSelectedEdgeKey(null);
      if (typeof onSelectNode === 'function') onSelectNode(node);
    },
    [disabled, connectSourceId, onConnect, onSelectNode],
  );

  /** Double-clic sur un nœud : suppression (avec ses arêtes). */
  const handleNodeDoubleClick = useCallback(
    (node) => {
      if (disabled) return;
      if (typeof onDeleteNode === 'function') onDeleteNode(node);
      if (selectedNodeId === node.id) {
        setSelectedNodeId(null);
        if (typeof onSelectNode === 'function') onSelectNode(null);
      }
      if (connectSourceId === node.id) {
        setConnectSourceId(null);
        setCursor(null);
      }
    },
    [disabled, onDeleteNode, selectedNodeId, onSelectNode, connectSourceId],
  );

  /** Clic sur une arête : sélection. */
  const handleEdgeClick = useCallback(
    (edge, event) => {
      if (disabled) return;
      event.stopPropagation();
      const key = edgeKey(edge);
      setSelectedEdgeKey(key);
      setSelectedNodeId(null);
      if (typeof onSelectEdge === 'function') onSelectEdge(edge);
    },
    [disabled, onSelectEdge],
  );

  /** Double-clic sur une arête : suppression. */
  const handleEdgeDoubleClick = useCallback(
    (edge) => {
      if (disabled) return;
      if (typeof onDeleteEdge === 'function') onDeleteEdge(edge);
      if (selectedEdgeKey === edgeKey(edge)) {
        setSelectedEdgeKey(null);
        if (typeof onSelectEdge === 'function') onSelectEdge(null);
      }
    },
    [disabled, onDeleteEdge, selectedEdgeKey, onSelectEdge],
  );

  /** Clic sur le fond : désélectionne tout (et annule une connexion). */
  const handleBackgroundClick = useCallback(() => {
    if (panRef.current?.moved) return;
    setSelectedNodeId(null);
    setSelectedEdgeKey(null);
    setConnectSourceId(null);
    setCursor(null);
    if (typeof onSelectNode === 'function') onSelectNode(null);
    if (typeof onSelectEdge === 'function') onSelectEdge(null);
  }, [onSelectNode, onSelectEdge]);

  /* ---------------------------------------------------------------- */
  /* Mode connexion                                                    */
  /* ---------------------------------------------------------------- */

  /** Bascule du mode connexion : le prochain clic sur un nœud cible crée un lien. */
  const toggleConnectMode = useCallback(() => {
    if (disabled) return;
    if (connectSourceId) {
      setConnectSourceId(null);
      setCursor(null);
      return;
    }
    if (selectedNodeId) {
      setConnectSourceId(selectedNodeId);
    }
  }, [disabled, connectSourceId, selectedNodeId]);

  /* ---------------------------------------------------------------- */
  /* Zoom / recentrage                                                 */
  /* ---------------------------------------------------------------- */

  /** Applique un zoom centré sur le centre du canvas. */
  const zoomBy = useCallback((factor) => {
    setView((prev) => {
      const scale = Math.min(2.5, Math.max(0.3, prev.scale * factor));
      const cx = (svgRef.current?.clientWidth || 800) / 2;
      const cy = (svgRef.current?.clientHeight || 500) / 2;
      // Conserve le point du plan sous le centre de l'écran.
      const planX = (cx - prev.x) / prev.scale;
      const planY = (cy - prev.y) / prev.scale;
      return { scale, x: cx - planX * scale, y: cy - planY * scale };
    });
  }, []);

  /** Recentre la vue sur le contenu du graphe. */
  const fitView = useCallback(() => {
    const svg = svgRef.current;
    if (!svg || nodes.length === 0) {
      setView({ x: 0, y: 0, scale: 1 });
      return;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const node of nodes) {
      const pos = nodePositions.get(node.id);
      if (!pos) continue;
      minX = Math.min(minX, pos.x);
      minY = Math.min(minY, pos.y);
      maxX = Math.max(maxX, pos.x + NODE_SIZE.width);
      maxY = Math.max(maxY, pos.y + (nodeHeights.get(node.id) ?? NODE_SIZE.height));
    }
    if (!Number.isFinite(minX)) {
      setView({ x: 0, y: 0, scale: 1 });
      return;
    }
    const width = svg.clientWidth || 800;
    const height = svg.clientHeight || 500;
    const contentW = maxX - minX + VIEW_PADDING * 2;
    const contentH = maxY - minY + VIEW_PADDING * 2;
    const scale = Math.min(1.5, Math.max(0.3, Math.min(width / contentW, height / contentH)));
    setView({
      scale,
      x: (width - (maxX - minX) * scale) / 2 - minX * scale,
      y: (height - (maxY - minY) * scale) / 2 - minY * scale,
    });
  }, [nodes, nodePositions, nodeHeights]);

  /* ---------------------------------------------------------------- */
  /* Rendu                                                             */
  /* ---------------------------------------------------------------- */

  // Géométries des arêtes (une seule passe pour le rendu et la sélection).
  const edgeGeometries = useMemo(() => {
    const map = new Map();
    for (const edge of edges) {
      map.set(
        edgeKey(edge),
        edgeGeometry(edge, nodePositions, NODE_SIZE.width, NODE_SIZE.height, nodeHeights),
      );
    }
    return map;
  }, [edges, nodePositions, nodeHeights]);

  // Ligne fantôme du mode connexion : du nœud source au curseur.
  const connectLine = useMemo(() => {
    if (!connectSourceId || !cursor) return null;
    const from = nodePositions.get(connectSourceId);
    if (!from) return null;
    const start = {
      x: from.x + NODE_SIZE.width,
      y: from.y + (nodeHeights.get(connectSourceId) ?? NODE_SIZE.height) / 2,
    };
    return `M ${start.x} ${start.y} L ${cursor.x} ${cursor.y}`;
  }, [connectSourceId, cursor, nodePositions, nodeHeights]);

  const connectMode = Boolean(connectSourceId);

  return (
    <section className="card graph-canvas" aria-label="Graphe du mini-jeu">
      <div className="card-header">
        <h2>Graphe</h2>
        <div className="btn-row">
          <button
            type="button"
            className={`btn btn-sm${connectMode ? ' btn-primary' : ''}`}
            onClick={toggleConnectMode}
            disabled={disabled || !selectedNodeId}
            title={
              connectMode
                ? 'Annuler la connexion en cours'
                : 'Créer un lien depuis le nœud sélectionné'
            }
          >
            {connectMode ? 'Annuler le lien' : 'Relier'}
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => zoomBy(1 / 1.2)}
            title="Dézoomer"
          >
            −
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => zoomBy(1.2)}
            title="Zoomer"
          >
            +
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={fitView}
            title="Recentrer la vue"
          >
            Recentrer
          </button>
        </div>
      </div>

      <div className="card-body">
        <p className="field-hint graph-help">
          {connectMode
            ? `Mode connexion : cliquez sur un nœud pour relier « ${connectSourceId} ».`
            : 'Clic : sélectionner · Glisser : déplacer · Double-clic : supprimer · Fond : déplacer la vue.'}
        </p>

        <svg
          ref={svgRef}
          className={`graph-svg${connectMode ? ' is-connecting' : ''}`}
          viewBox="0 0 1000 640"
          preserveAspectRatio="xMidYMid meet"
          onPointerDown={handleBackgroundPointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerLeave={handlePointerUp}
          onClick={handleBackgroundClick}
          role="img"
          aria-label={`Graphe : ${nodes.length} nœud(s), ${edges.length} arête(s)`}
        >
          <defs>
            <ArrowMarker id="gc-arrow" color="#5c6470" />
            <ArrowMarker id="gc-arrow-sel" color="#1f2a37" />
            <ArrowMarker id="gc-arrow-true" color={EDGE_TONES[EDGE_LABELS.TRUE].stroke} />
            <ArrowMarker id="gc-arrow-false" color={EDGE_TONES[EDGE_LABELS.FALSE].stroke} />
          </defs>

          <g transform={`translate(${view.x}, ${view.y}) scale(${view.scale})`}>
            {/* --- Arêtes --- */}
            {edges.map((edge) => {
              const key = edgeKey(edge);
              return (
                <EdgePath
                  key={key}
                  edge={edge}
                  geometry={edgeGeometries.get(key)}
                  selected={selectedEdgeKey === key}
                  onClick={(event) => handleEdgeClick(edge, event)}
                  onDoubleClick={() => handleEdgeDoubleClick(edge)}
                />
              );
            })}

            {/* --- Ligne fantôme du mode connexion --- */}
            {connectLine && (
              <path
                className="gc-connect-line"
                d={connectLine}
                fill="none"
                stroke="#3d5a80"
                strokeWidth={2}
                strokeDasharray="6 5"
                markerEnd="url(#gc-arrow)"
              />
            )}

            {/* --- Nœuds --- */}
            {nodes.map((node, index) => (
              <NodeCard
                key={node.id}
                node={node}
                position={nodePositions.get(node.id) || cascadePosition(index)}
                selected={selectedNodeId === node.id}
                connectSource={connectSourceId === node.id}
                connectTarget={connectMode && connectSourceId !== node.id}
                onPointerDown={(event) => handleNodePointerDown(node, event)}
                onClick={(event) => handleNodeClick(node, event)}
                onDoubleClick={() => handleNodeDoubleClick(node)}
              />
            ))}
          </g>
        </svg>

        {/* Légende des types de nœuds. */}
        <ul className="graph-legend" aria-label="Légende des types de nœuds">
          {NODE_TYPE_LIST.map((type) => (
            <li key={type} className="graph-legend-item">
              <span
                className="graph-legend-swatch"
                style={{ background: nodeColors(type).fill, borderColor: nodeColors(type).stroke }}
                aria-hidden="true"
              />
              {NODE_TYPE_LABELS[type]} ({type})
            </li>
          ))}
          <li className="graph-legend-item">
            <span className="graph-legend-swatch graph-legend-edge" aria-hidden="true" />
            arête : <strong style={{ color: EDGE_TONES[EDGE_LABELS.TRUE].stroke }}>oui</strong>
            {' / '}
            <strong style={{ color: EDGE_TONES[EDGE_LABELS.FALSE].stroke }}>non</strong>
          </li>
        </ul>
      </div>
    </section>
  );
}