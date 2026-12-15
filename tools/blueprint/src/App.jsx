/**
 * App.jsx — Composant racine de l'outil de blueprint de mini-jeux.
 *
 * Le blueprint est la source de vérité : toute modification passe par
 * `appReducer`. Mise en page en 3 zones :
 * - barre supérieure : titre, nom du mini-jeu,
 *   réinitialisation et badge des erreurs de validation ;
 * - palette verticale (gauche) pour ajouter des nœuds ;
 * - canvas central (`GraphCanvas`) ;
 * - barre latérale droite à onglets : Nœud | Simulation | YAML.
 */

import React, { useCallback, useMemo, useReducer, useState } from 'react';
import GraphCanvas from './components/GraphCanvas.jsx';
import NodeEditor from './components/NodeEditor.jsx';
import BlueprintYamlPanel from './components/BlueprintYamlPanel.jsx';
import SimulationPanel from './components/SimulationPanel.jsx';
import {
  createAction,
  createDefaultBlueprint,
  normalizeBlueprint,
  validateBlueprint,
  NODE_TYPES,
  NODE_TYPE_LIST,
  EDGE_LABELS,
  LIMITS,
} from './blueprintSchema.js';

/** Libellés français des types de nœuds (palette). */
const NODE_TYPE_BUTTON_LABELS = Object.freeze({
  [NODE_TYPES.START]: 'Début',
  [NODE_TYPES.CONDITION]: 'Condition',
  [NODE_TYPES.ACTION]: 'Action',
  [NODE_TYPES.END]: 'Fin',
});

/** Onglets de la barre latérale. */
const TABS = Object.freeze([
  { id: 'node', label: 'Nœud' },
  { id: 'simulation', label: 'Simulation' },
  { id: 'yaml', label: 'YAML' },
]);

const MAX_NAME_LENGTH = 80;

/* ------------------------------------------------------------------ */
/* Reducer : le blueprint est la source de vérité                     */
/* ------------------------------------------------------------------ */

/**
 * Génère un identifiant de nœud unique (non utilisé par un nœud existant).
 * @param {object[]} nodes liste des nœuds du blueprint
 * @param {string} prefix préfixe de l'identifiant (ex. `condition`)
 * @returns {string} identifiant unique
 */
function nextNodeId(nodes, prefix) {
  const used = new Set(
    (Array.isArray(nodes) ? nodes : []).map((node) => node && node.id),
  );
  let index = 1;
  let id = `${prefix}-${index}`;
  while (used.has(id)) {
    index += 1;
    id = `${prefix}-${index}`;
  }
  return id;
}

/**
 * Crée un nœud neuf du type demandé, prêt à être édité.
 * @param {string} type type de nœud (`start`, `condition`, `action`, `end`)
 * @param {object[]} nodes liste des nœuds existants (pour l'identifiant)
 * @returns {object} nœud normalisé
 */
function createNode(type, nodes) {
  const id = nextNodeId(nodes, type);
  const node = { id, type, label: NODE_TYPE_BUTTON_LABELS[type] || type };
  if (type === NODE_TYPES.CONDITION) {
    node.condition = { metric: 'kills', min: 1, max: null };
  }
  if (type === NODE_TYPES.ACTION) {
    node.actions = [createAction('killPlayer')];
  }
  return node;
}

/**
 * Reducer de l'application : `{ blueprint, selectedNodeId }`. Toute modification du blueprint repasse par
 * `normalizeBlueprint` pour rester dans le format du schéma.
 *
 * @param {object} state état courant
 * @param {object} action action à appliquer
 * @returns {object} nouvel état
 */
function appReducer(state, action) {
  switch (action.type) {
    /* Remplace le blueprint (édition YAML, chargement, réinitialisation). */
    case 'SET_BLUEPRINT':
      return {
        ...state,
        blueprint: normalizeBlueprint(action.blueprint),
        selectedNodeId: null,
      };

    /* Sélection d'un nœud (`null` pour tout désélectionner). */
    case 'SELECT_NODE':
      return { ...state, selectedNodeId: action.nodeId ?? null };

    /* Ajoute un nœud du type demandé (bornée par LIMITS.nodes.max). */
    case 'ADD_NODE': {
      const type = NODE_TYPE_LIST.includes(action.node_type)
        ? action.node_type
        : NODE_TYPES.ACTION;
      if (state.blueprint.nodes.length >= LIMITS.nodes.max) return state;
      const node = createNode(type, state.blueprint.nodes);
      return {
        ...state,
        blueprint: normalizeBlueprint({
          ...state.blueprint,
          nodes: [...state.blueprint.nodes, node],
        }),
        selectedNodeId: node.id,
      };
    }

    /* Applique un patch partiel au nœud sélectionné/édité. */
    case 'UPDATE_NODE': {
      const nodes = state.blueprint.nodes.map((node) =>
        node.id === action.id ? { ...node, ...action.patch } : node,
      );
      return {
        ...state,
        blueprint: normalizeBlueprint({ ...state.blueprint, nodes }),
      };
    }

    /* Supprime un nœud et les arêtes qui le touchent. */
    case 'DELETE_NODE': {
      const nodes = state.blueprint.nodes.filter((node) => node.id !== action.id);
      const edges = state.blueprint.edges.filter(
        (edge) => edge.from !== action.id && edge.to !== action.id,
      );
      return {
        ...state,
        blueprint: normalizeBlueprint({
          ...state.blueprint,
          nodes,
          edges,
        }),
        selectedNodeId:
          state.selectedNodeId === action.id ? null : state.selectedNodeId,
      };
    }

    /*
     * Ajoute une arête. Depuis un nœud condition, le libellé est attribué
     * automatiquement : `true` s'il est libre, sinon `false` ; un 3e lien
     * est refusé. Les autres nœuds produisent des arêtes sans libellé.
     */
    case 'ADD_EDGE': {
      const source = state.blueprint.nodes.find((node) => node.id === action.from);
      let label = null;
      if (source && source.type === NODE_TYPES.CONDITION) {
        const used = new Set(
          state.blueprint.edges
            .filter((edge) => edge.from === action.from)
            .map((edge) => edge.label),
        );
        if (!used.has(EDGE_LABELS.TRUE)) label = EDGE_LABELS.TRUE;
        else if (!used.has(EDGE_LABELS.FALSE)) label = EDGE_LABELS.FALSE;
        else return state;
      }
      const edge = { from: action.from, to: action.to, label };
      return {
        ...state,
        blueprint: normalizeBlueprint({
          ...state.blueprint,
          edges: [...state.blueprint.edges, edge],
        }),
      };
    }

    /* Supprime une arête (comparaison champ par champ). */
    case 'DELETE_EDGE': {
      const edges = state.blueprint.edges.filter(
        (edge) =>
          !(
            edge.from === action.edge.from &&
            edge.to === action.edge.to &&
            (edge.label ?? null) === (action.edge.label ?? null)
          ),
      );
      return {
        ...state,
        blueprint: normalizeBlueprint({ ...state.blueprint, edges }),
      };
    }

    /* Inverse le libellé true <-> false d'une arête de condition. */
    case 'TOGGLE_EDGE_LABEL': {
      const target = action.edge;
      const edges = state.blueprint.edges.map((edge) => {
        if (
          edge.from !== target.from ||
          edge.to !== target.to ||
          (edge.label ?? null) !== (target.label ?? null)
        ) {
          return edge;
        }
        if (edge.label === EDGE_LABELS.TRUE) return { ...edge, label: EDGE_LABELS.FALSE };
        if (edge.label === EDGE_LABELS.FALSE) return { ...edge, label: EDGE_LABELS.TRUE };
        return edge;
      });
      return {
        ...state,
        blueprint: normalizeBlueprint({ ...state.blueprint, edges }),
      };
    }

    /* Nom du mini-jeu (stocké tel quel pour permettre l'édition libre). */
    case 'SET_NAME':
      return {
        ...state,
        blueprint: {
          ...state.blueprint,
          name: String(action.name ?? '').slice(0, MAX_NAME_LENGTH),
        },
      };

    default:
      return state;
  }
}

/* ------------------------------------------------------------------ */
/* Composant racine                                                   */
/* ------------------------------------------------------------------ */

export default function App() {
  const [state, dispatch] = useReducer(appReducer, undefined, () => ({
    blueprint: createDefaultBlueprint(),
    selectedNodeId: null,
  }));
  const [activeTab, setActiveTab] = useState('node');
  const [showErrors, setShowErrors] = useState(false);

  const { blueprint, selectedNodeId } = state;

  const selectNode = useCallback((nodeId) => {
    dispatch({ type: 'SELECT_NODE', nodeId: nodeId ?? null });
    if (nodeId) setActiveTab('node');
  }, []);

  const handleSelectNode = useCallback(
    (node) => selectNode(node ? node.id : null),
    [selectNode],
  );

  const handleConnect = useCallback((from, to) => {
    dispatch({ type: 'ADD_EDGE', from, to });
  }, []);

  const handleToggleEdgeLabel = useCallback((edge) => {
    dispatch({ type: 'TOGGLE_EDGE_LABEL', edge });
  }, []);

  const handleDeleteNode = useCallback((node) => {
    dispatch({ type: 'DELETE_NODE', id: node.id });
  }, []);

  const handleDeleteEdge = useCallback((edge) => {
    dispatch({ type: 'DELETE_EDGE', edge });
  }, []);

  const handleBlueprintChange = useCallback((next) => {
    dispatch({ type: 'SET_BLUEPRINT', blueprint: next });
  }, []);

  const handleNodeChange = useCallback(
    (patch) => {
      if (!selectedNodeId) return;
      dispatch({ type: 'UPDATE_NODE', id: selectedNodeId, patch });
    },
    [selectedNodeId],
  );

  const handleAddNode = useCallback((type) => {
    dispatch({ type: 'ADD_NODE', node_type: type });
    setActiveTab('node');
  }, []);

  const handleReset = useCallback(() => {
    dispatch({ type: 'SET_BLUEPRINT', blueprint: createDefaultBlueprint() });
  }, []);

  const selectedNode = useMemo(
    () => blueprint.nodes.find((node) => node.id === selectedNodeId) ?? null,
    [blueprint.nodes, selectedNodeId],
  );

  const validationErrors = useMemo(() => validateBlueprint(blueprint), [blueprint]);

  /** Arêtes sortant du nœud condition sélectionné. */
  const selectedConditionEdges = useMemo(() => {
    if (!selectedNode || selectedNode.type !== NODE_TYPES.CONDITION) return [];
    return blueprint.edges.filter((edge) => edge.from === selectedNode.id);
  }, [blueprint.edges, selectedNode]);

  const resetKey = useMemo(
    () => `${blueprint.nodes.length}:${blueprint.edges.length}`,
    [blueprint.nodes.length, blueprint.edges.length],
  );

  const paletteFull = blueprint.nodes.length >= LIMITS.nodes.max;

  return (
    <div className="app">
      <header className="topbar">
        <h1 className="topbar-title">Blueprint</h1>
        <input
          type="text"
          className="topbar-name"
          aria-label="Nom du mini-jeu"
          placeholder="Nom du mini-jeu"
          value={blueprint.name ?? ''}
          maxLength={MAX_NAME_LENGTH}
          onChange={(e) => dispatch({ type: 'SET_NAME', name: e.target.value })}
        />
        <div className="topbar-actions">
          {validationErrors.length > 0 && (
            <div className="error-badge-wrap">
              <button
                type="button"
                className="error-badge"
                aria-expanded={showErrors}
                onClick={() => setShowErrors((v) => !v)}
                title="Afficher les erreurs de validation"
              >
                ⚠ {validationErrors.length}
              </button>
              {showErrors && (
                <ul className="error-badge-list" aria-label="Erreurs du blueprint">
                  {validationErrors.map((err, i) => (
                    <li key={i}>{err}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
          <button
            type="button"
            className="btn btn-sm btn-danger"
            onClick={handleReset}
            title="Revenir au graphe par défaut"
          >
            Réinitialiser
          </button>
        </div>
      </header>

      <div className="workspace">
        <nav className="palette" aria-label="Ajouter un nœud">
          {NODE_TYPE_LIST.map((type) => (
            <button
              key={type}
              type="button"
              className={`palette-btn palette-btn--${type}`}
              onClick={() => handleAddNode(type)}
              disabled={paletteFull}
              title={`Ajouter un nœud « ${NODE_TYPE_BUTTON_LABELS[type]} »`}
            >
              + {NODE_TYPE_BUTTON_LABELS[type]}
            </button>
          ))}
        </nav>

        <main className="canvas-area">
          <GraphCanvas
            blueprint={blueprint}
            onSelectNode={handleSelectNode}
            onConnect={handleConnect}
            onDeleteNode={handleDeleteNode}
            onDeleteEdge={handleDeleteEdge}
            resetKey={resetKey}
          />
        </main>

        <aside className="sidebar">
          <div className="tabs" role="tablist">
            {TABS.map((tab) => (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={activeTab === tab.id}
                className={`tab${activeTab === tab.id ? ' tab--active' : ''}`}
                onClick={() => setActiveTab(tab.id)}
              >
                {tab.label}
              </button>
            ))}
          </div>

          <div className="tab-panel" role="tabpanel" hidden={activeTab !== 'node'}>
              <>
                <NodeEditor node={selectedNode} onChange={handleNodeChange} disabled={false} />
                {selectedConditionEdges.length > 0 && (
                  <ul className="condition-edges" aria-label="Branches de la condition">
                    {selectedConditionEdges.map((edge) => (
                      <li key={`${edge.from}->${edge.to}:${edge.label}`}>
                        <span className="field-hint">
                          → {edge.to} : <strong>{edge.label ?? '(sans libellé)'}</strong>
                        </span>{' '}
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => handleToggleEdgeLabel(edge)}
                          disabled={
                            edge.label !== EDGE_LABELS.TRUE && edge.label !== EDGE_LABELS.FALSE
                          }
                        >
                          Inverser
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </>
          </div>
          <div className="tab-panel" role="tabpanel" hidden={activeTab !== 'simulation'}>
            <SimulationPanel blueprint={blueprint} onSelectNode={selectNode} />
          </div>
          <div className="tab-panel" role="tabpanel" hidden={activeTab !== 'yaml'}>
            <BlueprintYamlPanel
              blueprint={blueprint}
              onBlueprintChange={handleBlueprintChange}
            />
          </div>
        </aside>
      </div>
    </div>
  );
}
