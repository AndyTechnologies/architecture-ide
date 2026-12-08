# Architecture Documentation

> **Historical document — it describes the single-crate era and no longer matches the
> tree.** It was written while the whole backend was one crate, so it documents the
> layers as module paths under `src-tauri/src/` (`commands/`, `application/`, `domain/`,
> `infrastructure/`, `core/`, `models/`, `error.rs` — see "Backend Responsibilities"
> below), and it states as the key principle that there is "No HTTP, no WebSockets, no
> local server" ("Overview", below). Neither is true now: the backend is a Cargo workspace
> of six crates under `crates/` plus the host at `apps/desktop/src-tauri/`, and the
> business transport is a local gRPC server (`proto/architecture/v1/*.proto`,
> `crates/architecture-transport-grpc/`); `invoke` survives only as the deprecated
> business channel that F9 retires, plus the host plumbing that publishes the server
> endpoint. The `SessionManager` described below was deleted in F1.
>
> Superseded by `docs/rfc/RFC-001-refactor-grpc.md` (Accepted 2026-12-07 for F1–F7),
> ADR-030 … ADR-034 and `docs/rfc/f0.2/DEPENDENCY-GRAPH.md`. The body is kept unedited:
> it is the record of how the project got here.

## Overview

`architecture-ide` is a Tauri v2 desktop application foundation using React + TypeScript (frontend) and Rust (backend) with a clean separation of concerns. The architecture follows a **core-first, IPC-thin** pattern: business logic lives in pure Rust modules, Tauri commands act only as thin adapters, and the frontend communicates via a typed IPC layer.

```
┌─────────────────────────────────────────────────────────────────┐
│                        FRONTEND (React + TS)                    │
├─────────────────────────────────────────────────────────────────┤
│  src/features/StatisticsDemo.tsx   ← UI components              │
│  src/hooks/useStatistics.ts        ← UI state & lifecycle       │
│  src/lib/tauri/commands.ts         ← typed IPC wrappers         │
│  src/lib/tauri/types.ts            ← TS ↔ Rust DTO contracts    │
│  src/lib/tauri/events.ts           ← placeholder (unused)       │
└─────────────────────┬───────────────────────────────────────────┘
                      │ Tauri invoke (IPC)
                      ▼
┌─────────────────────────────────────────────────────────────────┐
│                        BACKEND (Rust)                           │
├─────────────────────────────────────────────────────────────────┤
│  src/commands/               ← thin adapters (invoke handlers)  │
│  src/application/            ← AppState + service orchestration │
│  src/domain/                 ← canonical models, no infra deps  │
│  src/infrastructure/         ← fs, ignore, hashing, config,     │
│                                manifests, walker, coordinator   │
│  src/core/                   ← pure logic (statistics demo)     │
│  src/models/                 ← DTOs with serde (camelCase)      │
│  src/error.rs                ← error types + IPC serialization  │
└─────────────────────────────────────────────────────────────────┘
```

**Key principle:** No HTTP, no WebSockets, no local server. All communication uses Tauri's native `invoke` (request-response) plus per-session `Channel`s for indexing progress.

---

## Frontend Responsibilities

| Layer | Path | Responsibility |
|-------|------|----------------|
| App composition | `src/app/App.tsx` | Root component, providers, routing (future) |
| Reusable UI | `src/components/` | Generic components (Button, Input, Table, etc.) |
| Features | `src/features/` | Feature-specific components + their local state |
| Hooks | `src/hooks/` | Shared UI logic, data fetching, lifecycle |
| IPC integration | `src/lib/tauri/` | **Only place that imports `@tauri-apps/api`** |
| Styles | `src/styles/` | Global CSS, design tokens |

**Rules:**
- Components are **presentational only** — no algorithms, no direct `invoke` calls.
- All backend calls go through `src/lib/tauri/commands.ts`.
- Types mirror Rust DTOs exactly (see `src/lib/tauri/types.ts`).
- No `any`, no `unknown` without narrowing.

---

## Backend Responsibilities

| Module | Path | Responsibility |
|--------|------|----------------|
| Commands | `src-tauri/src/commands/` | Tauri `#[command]` adapters only; validate input, delegate to an application service, map errors |
| Application | `src-tauri/src/application/` | `AppState` (`std::sync::RwLock`) and the workspace/indexing/graph/config services that orchestrate domain and infrastructure |
| Domain | `src-tauri/src/domain/` | Canonical identifiers, nodes/edges/graph, warnings, sessions, snapshots, workspace and project entities. No Tauri, ignore, Rayon or SQLite types |
| Infrastructure | `src-tauri/src/infrastructure/` | Concrete adapters: `filesystem` (bounded reads), `ignore` (`.gitignore`/`.ignore`/`.archide.ignore`/custom patterns), `hashing` (BLAKE3), `config` (RON), `persistence` (SQLite stubs, Phase 7), `manifest` (Cargo/npm/pnpm/tsconfig adapters), `walker` (discovery + classification), `indexing_coordinator` (shared Rayon pool, sessions), `workspace_discovery` (validated open, project discovery, `WorkspaceManager`) |
| Core | `src-tauri/src/core/` | **Pure computation** for the statistics demo; zero Tauri deps; fully unit-testable |
| Models | `src-tauri/src/models/` | DTOs with `#[derive(Serialize)]` + `#[serde(rename_all = "camelCase")]` |
| Errors | `src-tauri/src/error.rs` | `thiserror` `AppError` + serializable `AppErrorIpc` (tagged `code`/`message`) |

**Rules:**
- Commands do **not** contain algorithms — they adapt IPC → core/application → DTO.
- Core functions return `Result<T, AppError>` — no `unwrap()`/`expect()` in hot paths.
- Errors serialize to `{ "code": "...", "message": "..." }` for the frontend.
- Shared backend state lives in `application::AppState` behind `std::sync::RwLock`; there is no direct `tokio` dependency.

---

## IPC Architecture

### Commands (Request-Response) — **Current**

```typescript
// Frontend
import { calculateStatistics } from "@/lib/tauri/commands";
const result = await calculateStatistics([1, 2, 3]);
// result: { count: 3, sum: 6, mean: 2, median: 2, min: 1, max: 3, stdDev: 0.816... }
```

```rust
// Backend
#[tauri::command]
pub async fn calculate_statistics(values: Vec<f64>) -> Result<StatisticsSummaryDTO, AppError> {
    // validate → spawn_blocking(core::summarize) → map to DTO
}
```

- **Use for:** All current operations (synchronous request → response).
- **Transport:** Tauri `invoke` (JSON over IPC).
- **Error handling:** Structured `{ code, message }` — see [Error Strategy](#error-strategy).

### Events (Notifications) — **Not Implemented**

```typescript
// Future: listen for backend broadcasts
import { listen } from "@tauri-apps/api/event";
const unlisten = await listen("progress", (event) => { ... });
```

- **Use for:** One-way notifications (e.g., "file watcher triggered", "settings changed").
- **Not implemented** — no current need. Placeholder in `src/lib/tauri/events.ts`.

### Channels (Streaming) — **Implemented for indexing**

```typescript
// Frontend (wrapper not written yet; src/lib/tauri/ has no indexing wrapper)
const channel = new Channel<IndexingSessionDTO>();
invoke("start_indexing", { workspaceId, config, progressChannel: channel });
channel.onmessage = (session) => { /* status + progress */ };
```

- **Use for:** per-session indexing progress and bounded result notifications.
- **Backend:** `start_indexing` and `retry_indexing` accept `tauri::ipc::Channel<IndexingSessionDTO>`; `infrastructure::indexing_coordinator::SessionManager` holds one `Channel<IndexingProgress>` per session.
- **Current behaviour:** exactly one message is sent per run — the session DTO after the pipeline finishes. There is no per-batch or per-stage streaming yet.

### Registered commands — **Current**

`lib.rs` calls `.manage(application::AppState::new())` and registers all 13 handlers in `generate_handler!`: `calculate_statistics`, `open_workspace`, `close_workspace`, `list_workspaces`, `start_indexing`, `get_indexing_session`, `list_indexing_sessions`, `cancel_indexing`, `retry_indexing`, `get_global_config`, `save_global_config`, `get_project_config`, `save_project_config`. The Phase 1 commands are therefore reachable from the WebView; `src/lib/tauri/` still has no typed wrappers for them (Phase 5 UI work).

---

## Intensive Processing Strategy

| Concern | Solution |
|---------|----------|
| CPU-bound work blocks async executor | `tauri::async_runtime::spawn_blocking(move \|\| core::summarize(&data))` for the demo; indexing runs on a dedicated `std::thread` (`SessionManager`) or `async_runtime::spawn` (`commands`) |
| Input validation before expensive work | Check length, `NaN`/`Infinity` in command **before** `spawn_blocking`; workspace roots are validated (exists, directory, canonical) before discovery |
| Core testable without Tauri | `core::summarize` is a pure function `fn(&[f64]) -> Result<Statistics, AppError>`; `domain` and `infrastructure` have no Tauri types in their APIs |
| Large data transfer | Process in Rust, return only aggregated results (DTO); avoid `Vec<BigStruct>` over IPC |
| Concurrency control | One process-global Rayon pool (`std::sync::LazyLock` + `std::thread::available_parallelism()`), shared by every `IndexingCoordinator`; files are read/hashed in batches of 100 |
| Parallelism within core | `rayon::par_iter` inside `walker::read_and_hash_parallel`, executed through `thread_pool.install` |
| Async runtime | No direct `tokio` dependency; `std::sync::RwLock` for shared state and `tauri::async_runtime` only at the command boundary |

**Do not:** Run heavy loops in React, use `async` for CPU-bound work, `unwrap()` in production, send MB of JSON over IPC.

---

## Phase 1 Backend — Workspace Discovery and Indexing

The Phase 1 engine lives entirely in Rust; the frontend is unchanged.

```text
commands::start_indexing
  └─ application::indexing_service (session registry)
  └─ async_runtime::spawn → commands::run_indexing_background
       └─ infrastructure::indexing_coordinator::IndexingCoordinator::run_indexing
            1. ignore::WorkspaceIgnore::new(root)      // load/create .archide.ignore
            2. walker::discover_and_classify(...)      // ignore + FileClassification, sorted
            3. walker::read_and_hash_parallel(...)     // bounded reads + BLAKE3 on the shared pool
            4. snapshot::SourceSnapshot::new(...)      // SnapshotId over the full manifest
            5. re-discover + re-hash → SourceSnapshot::verify
            6. session complete (status + snapshot id written together)
```

| Concern | Where |
|---|---|
| Validated workspace open, project discovery, multi-workspace manager | `infrastructure::workspace_discovery` |
| Manifest adapters (Cargo, npm, pnpm, tsconfig) | `infrastructure::manifest`, `domain::project::{ManifestAdapter, ManifestRegistry}` |
| Ignore rules and `.archide.ignore` creation | `infrastructure::ignore` |
| Classification and deterministic discovery order | `infrastructure::walker` |
| Bounded read + BLAKE3 | `infrastructure::filesystem`, `infrastructure::hashing` |
| RON global/project configuration | `infrastructure::config` |
| Sessions, shared pool, progress, verification | `infrastructure::indexing_coordinator` |
| Snapshot identity and verification issue set | `domain::architecture::{identifiers, snapshot}` |

Known limitations at the end of Phase 1 are classified as closed or open, each with file-level evidence, in [`docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`](bible/PHASE-01-IMPLEMENTATION-REPORT.md#15-remaining-limitations). Still open: config re-evaluation inside snapshot verification, `.archide.ignore` creation failure falling back to an error, cross-file ignore negation, unexpanded member globs, empty dependency extraction, an end-to-end mutation test, fixture-driven tests, per-stage channel progress, constant adapter versions, unmerged project ignore rules and SQLite persistence.

### Running the Phase 1 checks

```bash
# Backend (works without a display)
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml   # 119 tests
cargo check --manifest-path src-tauri/Cargo.toml

# Focused infrastructure suites
cargo test --manifest-path src-tauri/Cargo.toml infrastructure::

# Frontend
bun run lint && bun run typecheck && bun run test && bun run build
```

`bun tauri dev` requires a graphical display and was not verified in the current environment.

---

## Error Strategy

### Rust Side (`src-tauri/src/error.rs`)

```rust
#[derive(Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "code", content = "message")]
pub enum AppError {
    #[error("empty input")] EmptyInput,
    #[error("non finite value at index {idx}")] NonFiniteValue { idx: usize },
    #[error("too many values (max 1_000_000)")] TooManyValues,
    #[error("internal error: {message}")] Internal { message: String },
}
```

- Tagged enum → serializes to `{ "code": "empty_input", "message": "empty input" }`.
- `Internal` variant **never exposes internal details** in `message` (generic "internal error").

### Frontend Side (`src/lib/tauri/types.ts`)

```typescript
export interface IpcError {
  code: string;
  message: string;
}
```

- Hook `useStatistics` surfaces `error: IpcError | null` — UI decides how to display.
- No silent fallbacks; errors are visible and actionable.

---

## State Management

- **No global stores** (Redux, Zustand, Context for data).
- **Component state** (`useState`, `useReducer`) for UI-only state.
- **Hook state** (`useStatistics`) for server-state lifecycle (loading/data/error/refetch).
- **Backend shared state**: `application::AppState` holds the open workspaces, one `Arc<ManifestRegistry>` and one `Arc<IndexingCoordinator>` behind `std::sync::RwLock`, and is installed with `.manage()` so every command receives it through Tauri `State`.
- **No duplicate state**: Frontend does not mirror backend data structures.

---

## Security & Capabilities

### Capabilities (`src-tauri/capabilities/default.json`)

```json
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": ["core:default"]
}
```

- **Minimum permissions**: Only `core:default` (window management, basic IPC).
- **No** `opener`, `fs`, `shell`, `http`, `dialog` unless a feature requires it.

### Content Security Policy (`src-tauri/tauri.conf.json`)

```json
"csp": {
  "default-src": "'self'",
  "connect-src": "ipc: http://ipc.localhost",
  "img-src": "'self' asset: http://asset.localhost data:",
  "style-src": "'self' 'unsafe-inline'",
  "script-src": "'self'",
  "object-src": "'none'",
  "base-uri": "'self'",
  "frame-ancestors": "'none'"
},
"devCsp": {
  "connect-src": "ipc: http://ipc.localhost http://localhost:1420 ws://localhost:1420",
  "script-src": "'self' 'unsafe-inline'"
}
```

- Production CSP is restrictive; `devCsp` allows Vite HMR (`ws://localhost:1420`) and inline scripts.
- No `eval`, no external scripts, no inline styles beyond what Vite needs.

### Input Validation

- **Frontend validates for UX** (immediate feedback).
- **Backend re-validates every input** (security boundary) — never trust frontend validation.

---

## Adding New Functionality (Checklist)

Follow the **core-first, IPC-thin** pattern:

1. **Core** (`src-tauri/src/core/`)
   - Add pure function `fn process(input: &Input) -> Result<Output, AppError>`
   - Unit test it (no Tauri needed)

2. **Models** (`src-tauri/src/models/`)
   - Add DTO `OutputDTO` with `#[serde(rename_all = "camelCase")]`
   - Implement `From<Output> for OutputDTO`
   - Test serialization (keys are camelCase, no snake_case)

3. **Errors** (`src-tauri/src/error.rs`)
   - Add variant to `AppError` if new failure mode
   - Ensure `Serialize` + tagged representation

4. **Command** (`src-tauri/src/commands/`)
   - Add `#[tauri::command] async fn do_work(input: InputDTO) -> Result<OutputDTO, AppError>`
   - Validate early (length, finiteness, etc.)
   - Delegate to `spawn_blocking(core::process)`
   - Map `JoinError` → `AppError::Internal`
   - Convert `core::Output` → `OutputDTO`

5. **Types** (`src/lib/tauri/types.ts`)
   - Add `Output` interface matching DTO (camelCase)
   - Add `Input` interface if complex

6. **Commands wrapper** (`src/lib/tauri/commands.ts`)
   - Export `doWork(input: Input): Promise<Output>`
   - Call `invoke("do_work", { input })`
   - Handle transport errors → `IpcError`

7. **Hook** (`src/hooks/useDoWork.ts`)
   - Return `{ data, loading, error, refetch }`
   - Manage lifecycle, allow retry

8. **Feature/Component** (`src/features/...`)
   - Build UI using the hook
   - Handle empty/loading/error/success states

9. **Tests**
   - Core: unit tests in Rust
   - Models: serialization tests in Rust
   - Commands: mock `invoke` in Vitest
   - Hook: `renderHook` tests
   - Component: UI integration tests

10. **Verify**
    - `bun run lint && bun run typecheck && bun run test && bun run build`
    - `cargo fmt --check && cargo clippy && cargo test`

---

## Project Structure

```
architecture-ide/
├── docs/
│   ├── ARCHITECTURE.md          ← this file
│   └── bible/                   ← product/technical Bible + phase reports
├── src/
│   ├── app/
│   │   ├── App.tsx              ← root component
│   │   └── App.css
│   ├── components/              ← (empty, for future shared UI)
│   ├── features/
│   │   └── StatisticsDemo/      ← demo feature
│   │       ├── StatisticsDemo.tsx
│   │       ├── StatisticsDemo.css
│   │       └── StatisticsDemo.test.tsx
│   ├── hooks/
│   │   ├── useStatistics.ts
│   │   └── useStatistics.test.tsx
│   ├── lib/
│   │   └── tauri/
│   │       ├── types.ts         ← TS ↔ Rust contracts
│   │       ├── commands.ts      ← invoke wrappers
│   │       ├── events.ts        ← placeholder
│   │       └── commands.test.ts
│   ├── styles/                  ← (empty, for global styles)
│   ├── main.tsx                 ← entry point
│   ├── test-setup.ts            ← Vitest setup
│   └── vite-env.d.ts
├── src-tauri/
│   ├── src/
│   │   ├── application/
│   │   │   └── mod.rs           ← AppState + workspace/indexing/graph/config services
│   │   ├── commands/
│   │   │   └── mod.rs           ← statistics + Phase 1 workspace/indexing/config commands
│   │   ├── core/
│   │   │   └── mod.rs           ← pure statistics logic (demo)
│   │   ├── domain/
│   │   │   ├── architecture/    ← identifiers, node, edge, graph, warnings, session, snapshot
│   │   │   ├── project/         ← Project, Package, ManifestAdapter, ManifestRegistry
│   │   │   ├── workspace/       ← Workspace, IgnoreConfig, FileClassification, defaults
│   │   │   └── mod.rs
│   │   ├── infrastructure/
│   │   │   ├── mod.rs           ← inline modules: filesystem, ignore, hashing, config,
│   │   │   │                       persistence, manifest, walker, indexing_coordinator,
│   │   │   │                       workspace_discovery
│   │   │   ├── walker_tests.rs
│   │   │   ├── workspace_discovery_tests.rs
│   │   │   ├── manifest_adapters_tests.rs
│   │   │   └── indexing_coordinator_tests.rs
│   │   ├── models/
│   │   │   └── mod.rs           ← DTOs (camelCase)
│   │   ├── error.rs             ← AppError + AppErrorIpc
│   │   ├── lib.rs               ← module tree + command registration
│   │   └── main.rs
│   ├── capabilities/
│   │   └── default.json
│   ├── Cargo.toml
│   └── tauri.conf.json
├── tests/
│   └── fixtures/                ← 11 discovery fixtures with README.md each
├── package.json
├── tsconfig.json
├── vite.config.ts
├── eslint.config.js
└── README.md
```

---

## Verification Commands

```bash
# Frontend
bun run lint        # ESLint flat config
bun run typecheck   # tsc --noEmit
bun run test        # Vitest (3 files / 26 tests)
bun run build       # tsc + vite build

# Backend
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml  # 119 tests
cargo check --manifest-path src-tauri/Cargo.toml

# Integration (requires a graphical display; not verified in headless environments)
bun tauri dev       # dev mode
```