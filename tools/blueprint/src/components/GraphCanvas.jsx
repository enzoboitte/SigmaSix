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
 * notifie chaque modification via `onChange(nextBlueprint)`. Les positions
 * des nœuds sont conservées dans un état interne (clé : identifiant du
 * nœud) : un nœud chargé sans position reçoit une position en cascade, et
 * les positions sont réinitialisées quand le graphe est remplacé
 * (`resetKey` change).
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
  EDGE_LABEL_LIST,
  LIMITS,
} from '../blueprintSchema.js';

/* ------------------------------------------------------------------ */
/* Géométrie et apparence                                              */
/* ------------------------------------------------------------------ */

/** Dimensions d'une carte (nœud) dans le plan du canvas. */
export const NODE_SIZE = Object.freeze({ width: 176, height: 64 });

/** Marge de sécurité autour du contenu pour le « recentrage ». */
const VIEW_PADDING = 60;

/** Décalage en cascade pour les nœuds sans position connue. */
const CASCADE_STEP = 28;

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

/**
 * Position de repli en cascade pour un nœud sans position connue.
 * @param {number} index indice du nœud dans la liste
 * @returns {{x: number, y: number}}
 */
function cascadePosition(index) {
  return {
    x: 60 + (index % 4) * (NODE_SIZE.width + 48),
    y: 60 + Math.floor(index / 4) * (NODE_SIZE.height + 40),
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
 * @param {number} h hauteur d'une carte
 * @returns {{path: string, mid: {x: number, y: number}}|null} `null` si un
 *   nœud est introuvable
 */
export function edgeGeometry(edge, positions, w = NODE_SIZE.width, h = NODE_SIZE.height) {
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

  const fromCenter = { x: from.x + w / 2 + px, y: from.y + h / 2 + py };
  const toCenter = { x: to.x + w / 2 + px, y: to.y + h / 2 + py };

  const start = anchorPoint(fromCenter, toCenter, w, h);
  const end = anchorPoint(toCenter, fromCenter, w, h);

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
  const { width: w, height: h } = NODE_SIZE;
  const label = truncate(node.label || node.id || node.type, 22);
  const sub = truncate(node.id, 20);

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
        fill={colors.fill}
        stroke={colors.stroke}
        strokeWidth={selected || connectSource ? 2.5 : 1.5}
      />
      <text
        className="gc-node-label"
        x={w / 2}
        y={h / 2 - 4}
        textAnchor="middle"
        fill={colors.text}
      >
        {label}
      </text>
      <text
        className="gc-node-id"
        x={w / 2}
        y={h / 2 + 16}
        textAnchor="middle"
        fill={colors.text}
        opacity={0.65}
      >
        {sub}
      </text>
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
  const color = selected ? '#a33d3d' : '#5c6470';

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
        strokeWidth={selected ? 2.5 : 1.8}
        markerEnd={`url(#gc-arrow${selected ? '-sel' : ''})`}
      />
      {label && (
        <g className="gc-edge-label" transform={`translate(${mid.x}, ${mid.y - EDGE_LABEL_OFFSET})`}>
          <rect
            x={-16}
            y={-11}
            width={32}
            height={20}
            rx={10}
            fill={edge.label === EDGE_LABELS.TRUE ? '#e7f2ea' : '#f6e9e9'}
            stroke={edge.label === EDGE_LABELS.TRUE ? '#2e7d5b' : '#a33d3d'}
            strokeWidth={1}
          />
          <text
            x={0}
            y={4}
            textAnchor="middle"
            fill={edge.label === EDGE_LABELS.TRUE ? '#1d4d38' : '#6e2a2a'}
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
 * @param {(blueprint: object) => void} [props.onChange] appelé à chaque
 *   modification du graphe (drag, suppression, connexion) avec le blueprint
 *   complet mis à jour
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
  onChange,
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
    [disabled, onDelete