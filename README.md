# Architecture IDE

Base técnica de aplicación de escritorio con **Tauri v2 + React 19 + TypeScript + Rust**.

Arquitectura limpia, verificada y extensible: React para toda la experiencia visual, Rust para lógica de rendimiento y acceso nativo, Tauri v2 como shell e IPC.

> **Documentación arquitectónica completa:** [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)

---

## Stack

| Capa | Tecnología | Versión |
|------|------------|---------|
| Frontend framework | React | 19 |
| Lenguaje frontend | TypeScript | ~6.0 (strict) |
| Build tool | Vite | 8 |
| Backend | Rust | 1.98 (edition 2024) |
| Desktop shell / IPC | Tauri | 2.13 |
| Gestor de paquetes | bun | 1.4+ |
| Testing frontend | Vitest + Testing Library | latest |
| Testing backend | cargo test | — |
| Linting | ESLint (flat config) | 9 |
| Formatter Rust | rustfmt | — |
| Linter Rust | Clippy | — |

---

## Requisitos

- **Node.js** ≥ 20 (o **bun** ≥ 1.4)
- **Rust** ≥ 1.98 (`rustup update stable`)
- **Linux**: `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `libayatana-appindicator3`, `librsvg2`, `gcc`, `pkg-config`
- **macOS**: Xcode Command Line Tools
- **Windows**: MSVC + WebView2 Runtime

---

## Instalación

```bash
# Clonar y entrar
cd architecture-ide

# Instalar dependencias frontend (bun)
bun install

# Verificar backend Rust
cd src-tauri && cargo check && cd ..
```

---

## Desarrollo

### Modo desarrollo (frontend + backend con hot reload)

```bash
bun tauri dev
```

- Frontend: Vite dev server en `http://localhost:1420` (HMR activo)
- Backend: Compilación incremental Rust
- Requiere display gráfico (X11/Wayland/macOS/Windows)

### Solo frontend (sin Rust)

```bash
bun run dev
```

Útil para trabajo puramente de UI.

---

## Build

### Frontend (producción)

```bash
bun run build
```

Genera `dist/` listo para empaquetar.

### Backend (release)

```bash
cargo build --manifest-path src-tauri/Cargo.toml --release
```

Binario en `src-tauri/target/release/architecture-ide` (o `.exe`).

### Aplicación completa (bundle)

```bash
bun tauri build
```

Genera instaladores en `src-tauri/target/release/bundle/`.

---

## Tests y Verificaciones

### Frontend

```bash
bun run lint        # ESLint (flat config)
bun run typecheck   # tsc --noEmit (TypeScript strict)
bun run test        # Vitest (26 tests)
bun run test:watch  # Vitest watch mode
```

### Backend

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml  # 119 tests
```

### Todo junto (CI)

```bash
bun run lint && bun run typecheck && bun run test && bun run build \
  && cargo fmt --manifest-path src-tauri/Cargo.toml -- --check \
  && cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings \
  && cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Estructura del Proyecto

```
architecture-ide/
├── docs/
│   └── ARCHITECTURE.md          # Documentación arquitectónica completa
├── src/
│   ├── app/                     # App root
│   ├── components/              # UI reutilizable (vacío por ahora)
│   ├── features/                # Features + sus componentes
│   │   └── StatisticsDemo/      # Demo vertical: IPC + UI + tests
│   ├── hooks/                   # Hooks compartidos (useStatistics)
│   ├── lib/
│   │   └── tauri/               # Capa IPC tipada (solo lugar con @tauri-apps/api)
│   │       ├── types.ts         # Contratos TS ↔ Rust
│   │       ├── commands.ts      # Wrappers invoke
│   │       └── events.ts        # Placeholder (Events/Channels no usados)
│   ├── styles/                  # Estilos globales
│   ├── main.tsx                 # Entry point
│   └── test-setup.ts            # Vitest setup
├── src-tauri/
│   ├── src/
│   │   ├── application/         # AppState + servicios (workspace/indexing/graph/config)
│   │   ├── commands/            # Adaptadores IPC (thin)
│   │   ├── core/                # Lógica pura (demo statistics)
│   │   ├── domain/              # Modelos canónicos (architecture, workspace, project)
│   │   ├── infrastructure/      # filesystem, ignore, hashing, config, manifest,
│   │   │                        # walker, indexing_coordinator, workspace_discovery
│   │   ├── models/              # DTOs serde (camelCase)
│   │   ├── error.rs             # Errores + serialización IPC
│   │   ├── lib.rs               # Árbol de módulos + registro de comandos
│   │   └── main.rs              # Entry point binario
│   ├── capabilities/
│   │   └── default.json         # core:default only
│   ├── Cargo.toml
│   └── tauri.conf.json          # CSP + devCsp configurados
├── package.json
├── tsconfig.json
├── vite.config.ts
├── eslint.config.js
└── README.md
```

---

## Demo Vertical (Prueba de Integración)

La feature `StatisticsDemo` demuestra el flujo completo:

```
React input → lib/tauri/commands.ts (invoke)
    ↓ Tauri IPC
Rust command → spawn_blocking → core::summarize (puro)
    ↓ Result
DTO (camelCase) → TypeScript → Hook → UI
```

**Prueba manual:**
1. `bun tauri dev`
2. En la UI: ingresa números separados por comas (ej: `1, 2, 3, 4, 5`)
3. Click **Calcular** → verás `count`, `sum`, `mean`, `median`, `min`, `max`, `stdDev`
4. Botones de prueba de errores: **Empty**, **NaN**, **Too many**, **Valid**

---

## Backend Phase 1 — Workspace Discovery & Indexing

Phase 1 adds a working Rust indexing foundation; the React frontend is unchanged.

```text
open a root → validate (exists, directory, canonical) → WorkspaceId from the canonical path
            → load/create .archide.ignore (create_new, never overwritten)
            → discover manifests (Cargo.toml, package.json, pnpm-workspace.yaml, tsconfig.json)
            → discover + classify files (ignore rules, FileClassification, sorted)
            → bounded read + BLAKE3 hash on one shared Rayon pool
            → SourceSnapshot (SnapshotId over the full manifest)
            → re-discover + re-hash → verify → publish snapshot id only when consistent
```

| What | Where |
|---|---|
| Validated workspace open, project discovery, multi-workspace manager | `src-tauri/src/infrastructure/mod.rs` (`workspace_discovery`) |
| Manifest adapters | `manifest` (`cargo`, `npm`, `pnpm`, `typescript`) |
| Ignore rules and `.archide.ignore` | `ignore` |
| Classification and deterministic ordering | `walker` |
| Bounded reads and BLAKE3 | `filesystem`, `hashing` |
| Session coordinator, shared pool, progress, verification | `indexing_coordinator` |
| RON config | `config` (`GlobalConfig` in the platform config dir, `ProjectConfig` in `<workspace>/.architecture-ide/config.ron`) |
| Snapshot identity and verification | `src-tauri/src/domain/architecture/{identifiers,snapshot}.rs` |

Registered IPC commands (see `docs/bible/DATA_PERSISTENCE_AND_IPC.md`, section 9.3): `open_workspace`, `close_workspace`, `list_workspaces`, `start_indexing`, `get_indexing_session`, `list_indexing_sessions`, `cancel_indexing`, `retry_indexing`, `get_global_config`, `save_global_config`, `get_project_config`, `save_project_config`, plus the Phase 0 `calculate_statistics` demo. `lib.rs` installs `AppState` with `.manage()` and registers all 13 in `invoke_handler`; `src/lib/tauri/` still has no typed wrappers for the Phase 1 commands.

Run the backend checks:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml   # 119 tests
cargo check --manifest-path src-tauri/Cargo.toml

# Phase 1 only
cargo test --manifest-path src-tauri/Cargo.toml infrastructure::
```

Status, evidence and remaining limitations: [`docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`](docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md). `bun tauri dev` was not verified in the implementation environment (no display).

---

## Añadir Nueva Funcionalidad

Ver checklist completo en [`docs/ARCHITECTURE.md#adding-new-functionality-checklist`](docs/ARCHITECTURE.md#adding-new-functionality-checklist).

Resumen: **core-first, IPC-thin**
1. Core Rust puro (testable sin Tauri)
2. DTO con `serde(rename_all = "camelCase")`
3. Error variant si aplica
4. Command thin adapter (`spawn_blocking` → core)
5. Types TS espejo
6. Wrapper `invoke` en `lib/tauri/commands.ts`
7. Hook React con lifecycle
8. Componente + tests

---

## Memoria del Proyecto (Engram)

Las memorias del agente (decisiones, descubrimientos, contexto) se versionan en `.engram/`
como chunks exportados, para que todo el equipo comparta el mismo conocimiento del proyecto.

> **Sincronizar es obligatorio, no opcional.** Si se trabaja en conjunto y no sincronizás, el otro
> razona sobre memoria vieja y lo que aprendiste se pierde. Es parte del trabajo, no un extra.

```bash
engram sync --import   # AL EMPEZAR: trae las memorias del repo a tu store local
engram sync            # AL TERMINAR: exporta lo tuyo a un chunk nuevo
git add .engram/ && git commit -m "sync engram memories"
```

Antes de abrir un PR, el `.engram/` de la rama tiene que estar al día: un PR sin sync deja al
revisor sin el contexto con el que se tomó la decisión.

> **Detalle del flujo, checklist de PR, resolución de conflictos y privacidad:** [`docs/ENGRAM.md`](docs/ENGRAM.md)

---

## Seguridad

- **CSP restrictiva** en producción (`tauri.conf.json` → `app.security.csp`)
- **devCsp** permite HMR de Vite en desarrollo
- **Capability mínima**: solo `core:default`
- **Validación dual**: frontend (UX) + backend (seguridad)
- **Sin plugins extra** (`opener`, `fs`, `shell` no incluidos)

---

## Scripts Disponibles

| Script | Descripción |
|--------|-------------|
| `bun run dev` | Vite dev server solo |
| `bun run build` | TypeScript + Vite build producción |
| `bun run preview` | Preview de `dist/` |
| `bun run tauri` | CLI Tauri |
| `bun tauri dev` | Dev completo (frontend + backend) |
| `bun tauri build` | Bundle instaladores |
| `bun run lint` | ESLint |
| `bun run typecheck` | tsc --noEmit |
| `bun run test` | Vitest run |
| `bun run test:watch` | Vitest watch |

---

## Licencia

MIT — base técnica para proyectos propios.