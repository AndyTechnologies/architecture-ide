# Architecture Graph, Layout & User Experience

## 1. Canonical graph versus view

The Architecture Graph is the canonical normalized model. The UI must never directly render parser AST nodes or use React Flow state as the source of truth.

```text
Canonical Architecture Graph
          │
          ▼
   Graph Projection
          │
          ▼
   Layout Input Model
          │
          ▼
 Deterministic Layout Engine
          │
          ▼
 Renderer-neutral Layout DTO
          │
          ▼
 React Visualization Adapter
```

A projection selects, aggregates or collapses nodes/edges for one combination of viewpoint and abstraction. It does not alter canonical persisted facts.

## 2. MVP views

The MVP exposes two selectors:

- Viewpoint: `Physical` / `Logical`.
- Abstraction: `Project` / `Module`.

### Physical / Project

Shows workspace and project boundaries with top-level physical organization. Avoid overwhelming the view with every leaf file. Large directories may be aggregated.

### Physical / Module

Shows directory/file hierarchy, filtered to admitted files and relevant metadata. This is the closest view to a conventional project explorer, but its purpose is architectural navigation rather than editing.

### Logical / Project

Shows detected projects, packages/workspaces and recognized package dependencies. Include known external dependencies only when manifest/resolution evidence identifies them.

### Logical / Module

Shows language modules and resolved module dependencies/imports. Unresolved imports are available as warnings and must not be drawn as confirmed links.

## 3. Graph projection rules

The projection layer must define:

- Which canonical node kinds are visible in each view.
- Which relationship kinds are visible.
- How lower-level nodes are grouped/aggregated.
- How edge aggregation preserves provenance and multiplicity.
- How hidden/collapsed elements are counted and inspected.
- How unresolved warnings are surfaced without manufacturing graph nodes.

A grouped edge may represent multiple canonical edges. It must retain references to all represented edge IDs so the Inspector can explain the aggregate.

## 4. Visual style

Use Archify's architecture-diagram presentation as the primary visual reference:

- Component cards with clear labels and optional metadata.
- Grouping boundaries for projects/packages/layers where evidence supports them.
- Directional connectors with readable routing and labels.
- Clear distinction between containment and dependency edges.
- Visual states for external dependencies and supported warnings.
- Secondary Atlas-inspired dependency analysis perspective, not a replacement for the main architecture canvas.

Do not copy Archify's source implementation, schema or product constraints. Our canonical graph is source-derived and more detailed than a hand-authored communication diagram.

## 5. Renderer strategy

React Flow (`@xyflow/react`) is a candidate for the initial interactive canvas because it provides node/edge interaction, viewport navigation and custom nodes. It is not yet a hard domain dependency.

Before locking the renderer, perform a technical spike using representative small/medium/large synthetic graphs. Verify:

- Node/edge rendering cost.
- Pan/zoom responsiveness.
- Custom node layout and edge routing.
- Grouping/collapse support.
- Accessibility and keyboard interaction.
- Ability to render only a projected/visible subset.

If DOM-based rendering is insufficient for the intended large-graph workload, retain the graph/layout contracts and evaluate Canvas/WebGL rendering. The renderer adapter is the only layer that should know the library-specific API.

## 6. Large graph behavior

The UI must not attempt to render all graph nodes at all levels simultaneously.

Use:

- Hierarchical aggregation.
- Expand-on-demand groups.
- Filtering by node/edge/language/package kind.
- Viewport-aware rendering or virtualization.
- Edge decluttering at low zoom levels.
- Progressive detail: project/package first, modules/files after expansion.
- Limits on displayed relation density with an explicit indication when content is aggregated/hidden.

Backend projection should provide bounded view models. Do not send entire ASTs or source contents over IPC to render a graph.

## 7. Required interactions

- Zoom and pan.
- Select node and edge.
- Expand/collapse groups.
- Navigate to a deeper abstraction or related projection.
- Filter nodes and edge types.
- Highlight incoming and outgoing dependencies.
- Inspect source-backed metadata and unresolved warnings.
- Center/focus a selected element.
- Navigate between physical and logical representations.
- Preserve per-workspace view state when switching tabs.

Diagram editing is explicitly deferred beyond MVP. The graph is a read-only reflection of source structure in v1.0.

## 8. Workspace UI layout

Each opened workspace has an independent tab and independent state. Switching tabs must not mix names, languages, explorer content, graph data, selection, warnings or indexing progress.

Primary layout regions:

1. Workspace tab bar.
2. Viewpoint/abstraction controls and detected-language indicators.
3. Contextual Explorer (physical tree or logical hierarchy).
4. Architecture Canvas.
5. Inspector for selected graph element.
6. Architecture Analysis and warnings area/panel.
7. Bottom status bar for active workspace indexing lifecycle.

The Explorer is contextual: Physical displays directories/files; Logical displays projects/packages/modules. It is not a separate representation store.

## 9. Workspace tab lifecycle

A tab is keyed by a stable workspace identity for the current application session. The UI can open multiple workspaces. Each tab owns:

- Workspace ID and display name.
- Detected projects/packages/languages.
- Current graph snapshot ID.
- Selected viewpoint and abstraction.
- Current projection and selected item.
- Inspector state.
- Warning/analysis state.
- Current indexing session ID/status/progress.

Closing a tab does not automatically delete its persisted index/cache. Workspace cache lifecycle is handled separately.

## 10. Architecture Analysis UI

Architecture Analysis is a distinct panel or section, not an overlay that modifies structural facts. It shows graph-derived metrics and diagnostics with links back to involved nodes/edges and source evidence.

MVP items: in/out degree, isolated nodes, unresolved/ambiguous imports, external dependency counts and dependency cycles. Coupling should be presented descriptively and not as an unqualified quality score.

## 11. Future directions

Future, not MVP:

- User-authored architecture diagrams/overlays.
- Diagram editing and architecture-intent comparison.
- Alternative layouts and visualizations.
- Symbol and call-graph views.
- Agent-guided architecture design and source restructuring.
- Plugins providing custom layouts, views and renderer adapters.

Any future user-authored architecture intent must remain distinct from source-derived facts and must be explicitly labeled.
