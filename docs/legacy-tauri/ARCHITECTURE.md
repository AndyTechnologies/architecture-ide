# Architecture Documentation

> **SUPERSEDED as a specification (2026-12-06).** Documentation of the previous Tauri/React prototype, kept as historical reference only. Current authority: [`kit/docs/ARCHITECTURE.md`](../../kit/docs/ARCHITECTURE.md) and [`kit/docs/DECISIONS.md`](../../kit/docs/DECISIONS.md). See [README.md](README.md).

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
│  src/commands/statistics.rs   ← thin adapters (invoke handlers) │
│  src/core/mod.rs              ← pure logic (testable w/o Tauri) │
│  src/models/mod.rs            ← DTOs with serde (camelCase)     │
│  src/error.rs                 ← error types + IPC serialization │
└─────────────────────────────────────────────────────────────────┘
```

**Key principle:** No HTTP, no WebSockets, no local server. All communication uses Tauri's native `invoke` (request-response).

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
| Commands | `src-tauri/src/commands/` | Tauri `#[command]` adapters only; validate input, delegate to core, map errors |
| Core | `src-tauri/src/core/` | **Pure computation**; zero Tauri deps; fully unit-testable |
| Models | `src-tauri/src/models/` | DTOs with `#[derive(Serialize)]` + `#[serde(rename_all = "camelCase")]` |
| Errors | `src-tauri/src/error.rs` | `thiserror` + manual `Serialize` (tagged `code`/`message`) |

**Rules:**
- Commands do **not** contain algorithms — they adapt IPC → core → DTO.
- Core functions return `Result<T, AppError>` — no `unwrap()`/`expect()` in hot paths.
- Errors serialize to `{ "code": "...", "message": "..." }` for the frontend.
- State sharing only via Tauri `State` if needed; no global `Mutex`/`Arc` without justification.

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

### Channels (Streaming) — **Not Implemented**

```typescript
// Future: receive progress chunks
const channel = new Channel<ProgressChunk>();
invoke("long_task", { onChunk: channel });
for await (const chunk of channel) { ... }
```

- **Use for:** Progress reporting, partial results, large data streaming.
- **Not implemented** — no current need. Documented here for when required.

---

## Intensive Processing Strategy

| Concern | Solution |
|---------|----------|
| CPU-bound work blocks async executor | `tauri::async_runtime::spawn_blocking(move \|\| core::summarize(&data))` |
| Input validation before expensive work | Check length, `NaN`/`Infinity` in command **before** `spawn_blocking` |
| Core testable without Tauri | `core::summarize` is a pure function `fn(&[f64]) -> Result<Statistics, AppError>` |
| Large data transfer | Process in Rust, return only aggregated results (DTO); avoid `Vec<BigStruct>` over IPC |
| Concurrency control | Limit concurrent `spawn_blocking` with semaphore if needed (future) |
| Parallelism within core | `rayon` only when profiling shows benefit (not added prematurely) |

**Do not:** Run heavy loops in React, use `async` for CPU-bound work, `unwrap()` in production, send MB of JSON over IPC.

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
- **Tauri `State`** only if multiple commands need shared mutable state (not used yet).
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
│   └── ARCHITECTURE.md          ← this file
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
│   │   ├── commands/
│   │   │   └── mod.rs
│   │   ├── core/
│   │   │   └── mod.rs
│   │   ├── models/
│   │   │   └── mod.rs
│   │   ├── error.rs
│   │   ├── lib.rs
│   │   └── main.rs
│   ├── capabilities/
│   │   └── default.json
│   ├── Cargo.toml
│   └── tauri.conf.json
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
bun run test        # Vitest (26 tests)
bun run build       # tsc + vite build

# Backend
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml  # 17 tests

# Integration
bun tauri dev       # dev mode (requires display)
```