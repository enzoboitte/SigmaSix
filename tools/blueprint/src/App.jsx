import { useState, useCallback, useMemo } from 'react';
import { useRef } from 'react';
import { Users, Workflow, Undo2, Redo2, FileCode2, Play, Trash2, Trophy, Crosshair, Plus } from 'lucide-react';
import GraphCanvas, { types, positionOf } from './components/GraphCanvas.jsx';
import NodeEditor from './components/NodeEditor.jsx';
import BlueprintYamlPanel from './components/BlueprintYamlPanel.jsx';
import SimulationPanel from './components/SimulationPanel.jsx';
import Settings from './components/Settings.jsx';
import teamsYaml from './examples/teams.yml?raw';
import { parse } from './yaml.js';
import { defaults, template } from './match.js';
import { normalizeBlueprint, validateBlueprint } from './blueprintSchema.js';

export default function App() {
  const flow = useRef(null);
  const [history, setHistory] = useState(() => ({ past: [], bp: template(), future: [] }));
  const { past, bp, future } = history;
  const [tab, setTab] = useState('Partie');
  const [selected, setSelected] = useState(null);
  const [trace, setTrace] = useState([]);
  const [epoch, reset] = useState(0);
  const [errorsOpen, toggle] = useState(false);
  const errors = useMemo(() => validateBlueprint(bp), [bp]);
  const node = bp.nodes.find((n) => n.id === selected);
  const save = useCallback(
    (next) => setHistory((h) => ({ past: [...h.past.slice(-79), h.bp], bp: next, future: [] })),
    [],
  );
  const update = (patch) => save({ ...bp, ...patch });
  function select(id) {
    setSelected(id);
    if (id) setTab('Nœud');
    else if (tab === 'Nœud') setTab('Partie');
  }
  function load(next) {
    save(normalizeBlueprint({ rules: { ...defaults }, variables: [], ...next }));
    select(null);
    reset((x) => x + 1);
  }
  function add(type) {
    let i = 1;
    while (bp.nodes.some((n) => n.id === type + '-' + i)) i++;
    const id = type + '-' + i;
    const positions = bp.nodes.map(positionOf);
    const position = { x: 0, y: 0 };
    while (positions.some((p) => Math.abs(p.x - position.x) < 250 && Math.abs(p.y - position.y) < 175)) {
      position.x += 295;
      if (position.x > 590) {
        position.x = 0;
        position.y += 205;
      }
    }
    const extra = {
      event: { event: 'kill' },
      condition: { condition: { metric: 'kills', min: 1, max: null } },
      action: { actions: [{ type: 'addScore', amount: 1, target: 'actor' }] },
    };
    update({ nodes: [...bp.nodes, { id, type, label: types[type][0], position, ...extra[type] }] });
    select(id);
    flow.current?.setCenter(position.x + 110, position.y + 60, {
      zoom: Math.max(0.8, flow.current.getZoom()),
      duration: 250,
    });
  }
  function remove(id) {
    update({
      nodes: bp.nodes.filter((n) => n.id !== id),
      edges: bp.edges.filter((e) => e.from !== id && e.to !== id),
    });
    select(null);
  }
  function edit(patch) {
    let edges = bp.edges;
    if (patch.type) edges = edges.filter((e) => e.from !== selected && e.to !== selected);
    const base = patch.type ? { id: node.id, label: node.label, position: node.position } : node;
    update({ nodes: bp.nodes.map((n) => (n === node ? { ...base, ...patch } : n)), edges });
  }
  function undo() {
    setHistory({ past: past.slice(0, -1), bp: past.at(-1), future: [bp, ...future] });
    select(null);
  }
  function redo() {
    setHistory({ past: [...past, bp], bp: future[0], future: future.slice(1) });
    select(null);
  }
  return (
    <div className="app">
      <header className="topbar">
        <h1 className="topbar-title">
          <Workflow />
          Blueprint
        </h1>
        <input
          className="topbar-name"
          aria-label="Nom du mini-jeu"
          value={bp.name}
          onChange={(e) => update({ name: e.target.value })}
        />
        <div className="topbar-actions">
          <button className="btn" title="Annuler" disabled={!past.length} onClick={undo}>
            <Undo2 size={16} />
          </button>
          <button className="btn" title="Rétablir" disabled={!future.length} onClick={redo}>
            <Redo2 size={16} />
          </button>
          {errors.length > 0 && (
            <div className="error-badge-wrap">
              <button className="error-badge" onClick={() => toggle(!errorsOpen)}>
                {errors.length} erreur(s)
              </button>
              {errorsOpen && (
                <ul className="error-badge-list">
                  {errors.map((e, i) => (
                    <li key={i}>{e}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
          <button className="btn" onClick={() => setTab('YAML')}>
            <FileCode2 size={16} />
            YAML
          </button>
          <button className="btn launch" onClick={() => setTab('Simulation')}>
            <Play size={15} />
            Simuler
          </button>
        </div>
      </header>
      <div className="workspace">
        <nav className="palette">
          <h3>Ajouter un nœud</h3>
          {Object.entries(types).map(([type, [label, Icon, color]]) => (
            <button
              className="tool"
              key={type}
              onClick={() => add(type)}
              disabled={bp.nodes.length >= 200}
            >
              <Icon size={17} color={color} />
              {label}
              <Plus size={14} />
            </button>
          ))}
          <h3>Modèles</h3>
          {Object.entries({
            battle: ['Battle royale', Trophy],
            teams: ['Arène 2 contre 2', Users],
            capture: ['Capture de zone', Crosshair],
            empty: ['Graphe vierge', Plus],
          }).map(([key, [label, Icon]]) => (
            <button
              key={key}
              className="tool"
              onClick={() => {
                load(key === 'teams' ? parse(teamsYaml) : template(key));
                setTab('Partie');
              }}
            >
              <Icon size={16} />
              {label}
            </button>
          ))}
          <p className="field-hint">
            Glissez d’une sortie vers l’entrée d’un autre nœud pour les relier. Utilisez la molette pour
            zoomer.
          </p>
        </nav>
        <main className="canvas-area">
          <GraphCanvas
            trace={tab === 'Simulation' ? trace : []}
            flow={flow} key={epoch}
            {...{ bp, selected, select, update, remove }}
          />
        </main>
        <aside className="sidebar">
          <div className="tabs">
            {['Partie', 'Nœud', 'Simulation', 'YAML'].map((t) => (
              <button
                key={t}
                className={'tab ' + (tab === t ? 'tab--active' : '')}
                onClick={() => setTab(t)}
              >
                {t}
              </button>
            ))}
          </div>
          <div className="tab-panel" hidden={tab !== 'Partie'}>
            <Settings {...{ bp, update }} />
          </div>
          <div className="tab-panel" hidden={tab !== 'Nœud'}>
            <NodeEditor key={selected} bp={bp} node={node} onChange={edit} />
            {node && (
              <button className="btn btn-danger" onClick={() => remove(selected)}>
                <Trash2 size={14} />
                Supprimer le nœud
              </button>
            )}
          </div>
          <div className="tab-panel" hidden={tab !== 'Simulation'}>
            {errors.length ? (
              <ul className="message message-error">
                {errors.map((e, i) => (
                  <li key={i}>{e}</li>
                ))}
              </ul>
            ) : (
              <SimulationPanel bp={bp} setTrace={setTrace} />
            )}
          </div>
          <div className="tab-panel" hidden={tab !== 'YAML'}>
            <BlueprintYamlPanel blueprint={bp} onBlueprintChange={load} />
          </div>
        </aside>
      </div>
    </div>
  );
}
