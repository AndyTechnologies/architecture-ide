# Phase 05 — Desktop Visualization Vertical Slice

**Goal:** make the deterministic engine usable through the Tauri desktop interface.

## Scope

- Workspace directory selection and tabs.
- Per-workspace project/language/view/indexing state.
- Physical/Logical and Project/Module controls.
- Contextual physical/logical Explorer.
- Architecture Canvas with component cards, boundaries and directed connectors.
- Inspector for nodes/edges and evidence.
- Warnings presentation and navigation.
- Bottom indexing status/progress/cancel/retry controls.
- Tauri Commands for bounded requests and per-session Channels for progress.
- Minimal directory-picker capability and secure Rust path validation.

## Acceptance criteria

- User can open and index a real local fixture workspace.
- Switching tabs never mixes project identity, graph, selection, warnings or progress.
- The correct projection is shown for each view selection.
- Node/edge selection opens correct Inspector evidence.
- Progress, cancellation and retry work across real IPC.
- UI components do not import Tauri APIs directly.
- React renders supplied graph/layout DTOs and performs no authoritative analysis.
- The selected renderer passes the documented graph-size spike; fallback decision is recorded if it does not.
