import { useEffect, useMemo, useState } from 'react';
import {
  ReactFlow,
  Background,
  Controls,
  Handle,
  Position,
  MiniMap,
  applyNodeChanges,
} from '@xyflow/react';
import '@xyflow/react/dist/style.css';
import { Play, Zap, GitBranch, ListChecks, Flag } from 'lucide-react';
import { EVENTS, METRICS } from '../match.js';
import { ACTION_LABELS, TARGET_LABELS } from './NodeEditor.jsx';

export const types = {
  start: ['Début', Play, '#60d9b1'],
  event: ['Événement', Zap, '#ff817d'],
  condition: ['Condition', GitBranch, '#f3bd69'],
  action: ['Action', ListChecks, '#70b4ff'],
  end: ['Fin', Flag, '#c3a0ff'],
};

function actionTitle(a) {
  const dest =
    a.mode === 'fixed'
      ? '(' + a.points[0].x + ', ' + a.points[0].y + ')'
      : a.points.length + ' pts' + (a.mode === 'radius' ? ' · r ' + a.radius : '');
  return 'Téléporter → ' + dest;
}
function describe(a) {
  switch (a.type) {
    case 'teleport':
      return actionTitle(a);
    case 'showText':
      return a.element + ' ← ' + a.message;
    case 'hideText':
      return 'Masquer ' + a.element;
    case 'addVariable':
      return a.variable + ' += ' + a.value;
    case 'setVariable':
      return a.variable + ' = ' + a.value;
    case 'broadcastMessage':
      return '« ' + a.message + ' »';
    case 'wait':
      return 'Attendre ' + a.amount + ' s';
    case 'addScore':
      return '+' + a.amount + ' pts · ' + TARGET_LABELS[a.target];
    case 'declareWinner':
      return 'Vainqueur · ' + TARGET_LABELS[a.target];
    case 'setGameState':
      return 'État → ' + a.state;
    default:
      return [ACTION_LABELS[a.type], a.amount, a.item, TARGET_LABELS[a.target]]
        .filter(Boolean)
        .join(' ');
  }
}
function lines(n) {
  if (n.type === 'action') return n.actions.map(describe);
  if (n.type === 'event')
    return n.event === 'zone'
      ? [
          n.zone.name + ' · ' + n.zone.seconds + ' s',
          '(' + n.zone.x + ', ' + n.zone.y + ') · r ' + n.zone.radius,
        ]
      : [EVENTS[n.event]];
  if (n.type === 'condition') {
    const c = n.condition;
    const metric = c.metric === 'variable' ? c.variable : METRICS[c.metric];
    const main =
      c.metric === 'killsEvery'
        ? 'Tous les ' + (c.every ?? '?') + ' kills'
        : c.metric === 'state'
          ? 'État = ' + c.state
          : c.min != null && c.min === c.max
            ? metric + ' = ' + c.min
            : (c.min == null ? '' : c.min + ' ≤ ') + metric + (c.max == null ? '' : ' ≤ ' + c.max);
    return [
      main,
      ...(c.tests ?? []).map((t) =>
        [c.mode === 'any' ? 'ou' : 'et', METRICS[t.key] ?? t.key, t.op, t.value].join(' '),
      ),
    ];
  }
  return [];
}
function Block({ data: n, selected }) {
  const [kind, Icon, color] = types[n.type];
  const branch = n.type === 'condition';
  return (
    <article className={'block' + (selected ? ' picked' : '')} style={{ '--tone': color }}>
      <header>
        <Icon size={16} />
        {kind}
      </header>
      <strong>{n.label || n.id}</strong>
      {lines(n).map((text, i) => (
        <div key={i} title={text}>
          {text}
        </div>
      ))}
      {!['event', 'start'].includes(n.type) && <Handle type="target" position={Position.Left} />}
      {branch
        ? ['true', 'false'].map((id, i) => (
            <footer key={id} style={{ '--tone': i ? '#ff817d' : '#60d9b1' }}>
              {i ? 'Faux' : 'Vrai'}
              <Handle type="source" position={Position.Right} id={id} />
            </footer>
          ))
        : n.type !== 'end' && <Handle type="source" position={Position.Right} />}
    </article>
  );
}
const nodeTypes = { block: Block };
export const positionOf = (n, i) => n.position ?? { x: (i % 3) * 295, y: Math.floor(i / 3) * 205 };

export default function GraphCanvas({ flow, trace, bp, selected, select, update, remove }) {
  const model = useMemo(
    () =>
      bp.nodes.map((n, i) => ({
        id: n.id,
        type: 'block',
        data: n,
        position: positionOf(n, i),
        selected: n.id === selected,
      })),
    [bp.nodes, selected],
  );
  const [nodes, setNodes] = useState(model);
  const [edgeId, setEdge] = useState(null);
  useEffect(() => {
    setNodes(model);
  }, [model]);
  const xs = useMemo(() => new Map(model.map((n) => [n.id, n.position.x])), [model]);
  const edges = useMemo(
    () =>
      bp.edges.map((e, i) => ({
        type: xs.get(e.from) >= xs.get(e.to) ? 'smoothstep' : 'default',
        id: String(i),
        source: e.from,
        target: e.to,
        sourceHandle: e.label,
        selected: edgeId === String(i),
        style: {
          stroke:
            edgeId === String(i)
              ? '#fff'
              : ({ true: '#60d9b1', false: '#ff817d' }[e.label] ?? '#92a7c3'),
          strokeWidth: 2.5,
        },
      })),
    [bp.edges, edgeId, xs],
  );
  function dropEdge(id) {
    update({ edges: bp.edges.filter((_, i) => String(i) !== id) });
    setEdge(null);
  }
  const visible = trace.length
    ? nodes.map((n) => ({ ...n, className: trace.includes(n.id) ? 'executed' : '' }))
    : nodes;
  return (
    <ReactFlow
      onInit={(instance) => {
        flow.current = instance;
      }}
      nodes={visible}
      edges={edges}
      nodeTypes={nodeTypes}
      fitView
      fitViewOptions={{ padding: 0.12, maxZoom: 1.15 }}
      minZoom={0.12}
      maxZoom={2}
      colorMode="dark"
      multiSelectionKeyCode={null}
      onNodesChange={(changes) => setNodes((list) => applyNodeChanges(changes, list))}
      onNodeClick={(_, n) => {
        setEdge(null);
        select(n.id);
      }}
      onPaneClick={() => {
        setEdge(null);
        select(null);
      }}
      onEdgeClick={(_, e) => {
        select(null);
        setEdge(e.id);
      }}
      onEdgeDoubleClick={(_, e) => dropEdge(e.id)}
      onEdgesChange={(changes) => {
        const e = changes.find((c) => c.type === 'select');
        if (e) setEdge(e.selected ? e.id : null);
      }}
      onDelete={({ nodes, edges }) => {
        if (nodes.length) remove(nodes[0].id);
        else if (edges.length) dropEdge(edges[0].id);
      }}
      onNodeDragStop={(_, n) =>
        update({ nodes: bp.nodes.map((x) => (x.id === n.id ? { ...x, position: n.position } : x)) })
      }
      isValidConnection={(c) =>
        c.source !== c.target &&
        !bp.edges.some((e) => e.from === c.source && e.to === c.target && e.label === c.sourceHandle)
      }
      onConnect={(c) =>
        update({ edges: [...bp.edges, { from: c.source, to: c.target, label: c.sourceHandle }] })
      }
    >
      <Background gap={20} size={1.4} color="#394453" />
      <Controls showInteractive={false} fitViewOptions={{ padding: 0.12, maxZoom: 1.15 }} />
      <MiniMap pannable zoomable nodeColor={(n) => types[n.data.type][2]} maskColor="#0d111988" />
      <div className="flow-caption">
        {bp.nodes.length} nœuds · {edges.length} liens
      </div>
      {edgeId != null && (
        <button className="btn unlink" onClick={() => dropEdge(edgeId)}>
          Supprimer le lien
        </button>
      )}
    </ReactFlow>
  );
}
