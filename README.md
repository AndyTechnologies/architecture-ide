# Architecture IDE

IDE de arquitectura: editor, terminal, Git, debugger y **grafos semánticos navegables** del código,
con agentes integrados.

> **Estado:** especificación aprobada + scaffolding de referencia.
> **Base de producto:** fork de **Zed/GPUI** (Rust) + **Architecture Engine** (fork de CodeGraph Rust)
> comunicados por **gRPC/Protobuf**.
> **La especificación autoritativa vive en [`kit/`](kit/)** — no en este README.

---

## Estado del proyecto

| Área | Estado real |
|---|---|
| Biblia, decisiones y arquitectura | Documentadas en `kit/` |
| Crate Rust de referencia (`kit/starter/architecture-core`) | Incluido como código; requiere `cargo test` |
| Contrato Protobuf | Borrador, sin bindings generados |
| Fork de Zed | No creado |
| Fork de CodeGraph | No creado |
| gRPC integrado | Pendiente |
| Render de diagramas en GPUI | Pendiente |
| Gentle Shell por RPC dentro del fork | Pendiente |
| Persistencia definitiva | **Pendiente de decisión (`D20`)** |
| Prototipo Tauri/React (`src/`, `src-tauri/`) | Legacy — no se le agregan features |

No se declara completa una fase porque sus documentos existan: ver `kit/docs/ROADMAP.md`.

## La especificación: `kit/`

| Documento | Para qué |
|---|---|
| [`kit/START_HERE.md`](kit/START_HERE.md) | Pasos concretos y qué funciona hoy |
| [`kit/docs/PROJECT_BIBLE.md`](kit/docs/PROJECT_BIBLE.md) | Visión, límites y arquitectura completa |
| [`kit/docs/DECISIONS.md`](kit/docs/DECISIONS.md) | **D01–D22**: decisiones aprobadas y abiertas |
| [`kit/docs/ROADMAP.md`](kit/docs/ROADMAP.md) | Fases verificables |
| [`kit/docs/ARCHITECTURE.md`](kit/docs/ARCHITECTURE.md) | Procesos, responsabilidades, concurrencia |
| [`kit/docs/DOMAIN_MODEL.md`](kit/docs/DOMAIN_MODEL.md) | Entidades, identidades, resolución |
| [`kit/docs/LEGACY_MIGRATION.md`](kit/docs/LEGACY_MIGRATION.md) | Qué del prototipo se reutiliza y qué no |
| [`kit/contracts/proto/architecture/v1/architecture.proto`](kit/contracts/proto/architecture/v1/architecture.proto) | Contrato gRPC |
| [`kit/AGENTS.md`](kit/AGENTS.md) · [`AGENTS.md`](AGENTS.md) | Reglas para agentes de programación |

Verificación de integridad del kit tal como se entregó:

```bash
cd kit && sha256sum -c MANIFEST.sha256
```

### Decisiones abiertas que bloquean código

- `D09` / `D20` — persistencia (RocksDB del índice + SQLite de preferencias **vs** índice en SQLite).
- `D21` — modelo físico del grafo público (proyección lógica vs copia materializada).
- `D22` — política de contratos y cambios semánticos.

Sin `D20` no se crean migraciones de base de datos.

---

## Prototipo legacy (Tauri v2 + React 19)

`src/`, `src-tauri/`, `index.html`, `vite.config.ts` y `package.json` son el **prototipo anterior**.
La nueva base no se construye encima de Tauri/React (`D02`): se migra lógica y documentación de forma
selectiva según [`kit/docs/LEGACY_MIGRATION.md`](kit/docs/LEGACY_MIGRATION.md).

Su documentación histórica está en [`docs/legacy-tauri/`](docs/legacy-tauri/) y **no tiene autoridad**
sobre la especificación vigente.

Lo reutilizable: modelo de grafo, evidencia, identidades lógicas, estados de resolución,
determinismo (`BTreeMap`), fixtures de parsing/manifest con sus tests y el conocimiento de UI/UX de
diagramas.

### Comandos del prototipo

```bash
bun install                      # dependencias frontend
bun tauri dev                    # app completa (requiere display + toolchain Rust)
bun run dev                      # sólo frontend (Vite, :1420)

bun run lint && bun run typecheck && bun run test && bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

> El toolchain Rust no está instalado en este entorno de desarrollo: los comandos `cargo` no son
> ejecutables hoy. Los tests y verificaciones del prototipo quedan pendientes de un entorno con Rust.

---

## Estructura del repositorio

```
architecture-ide/
├── kit/                     # ESPECIFICACIÓN AUTORITATIVA (adoptada 2026-12-06)
│   ├── docs/                # biblia, decisiones, arquitectura, dominio, roadmap
│   ├── contracts/           # Protobuf + ejemplos semánticos
│   ├── starter/             # crate Rust de referencia (architecture-core)
│   ├── agents/              # roles, prompts y plantillas
│   ├── skills/              # skills de proyecto
│   ├── config/              # referencias MCP / ACP / Gentle Shell RPC
│   ├── scripts/             # bootstrap y validación
│   └── sources/             # procedencia y avisos de terceros
├── docs/
│   ├── ENGRAM.md            # memoria del proyecto sincronizada por Git
│   └── legacy-tauri/        # documentación del prototipo anterior (sin autoridad)
├── src/                     # legacy: React 19
├── src-tauri/               # legacy: Rust + Tauri v2
├── .engram/                 # memorias Engram versionadas
├── AGENTS.md                # reglas para agentes
└── README.md
```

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

## Licencias y procedencia

El kit referencia Zed, CodeGraph, Gentle Shell y `pragmatic-engineering`. La procedencia, los avisos
de terceros y la regla de revisar licencias antes de crear forks están en
[`kit/sources/PROVENANCE.md`](kit/sources/PROVENANCE.md) y en `kit/docs/DECISIONS.md`.

## Licencia

Pendiente de definir para la nueva base. El prototipo legacy queda como referencia interna.
