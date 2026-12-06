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
cargo test --manifest-path src-tauri/Cargo.toml  # 17 tests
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
│   │   ├── commands/            # Adaptadores IPC (thin)
│   │   ├── core/                # Lógica pura (testable sin Tauri)
│   │   ├── models/              # DTOs serde (camelCase)
│   │   ├── error.rs             # Errores + serialización IPC
│   │   ├── lib.rs               # Registro de comandos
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

```bash
engram sync --import   # al clonar: trae las memorias del repo a tu store local
engram sync            # al terminar: exporta lo tuyo a un chunk nuevo
```

> **Detalle del flujo, resolución de conflictos y privacidad:** [`docs/ENGRAM.md`](docs/ENGRAM.md)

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