# AGENTS.md — cómo trabajar en architecture-ide

## 1. Qué es este proyecto

`architecture-ide` es un IDE de escritorio cuyo producto es el motor, no el editor: analiza el código
fuente de un workspace y deriva arquitectura desde evidencia —descubrimiento, hashing BLAKE3 de los
bytes exactos, snapshots verificados, identidades derivadas del contenido, IR canónico, resolución—
para proyectarla en vistas físicas y lógicas por nivel de proyecto y de módulo (`README.md`;
`docs/rfc/RFC-SERIES-MAP.md` §2). Se descubre desde el AST y el CST, no se adivina: el motor es local,
en Rust, sin LLM ni APIs externas, y determinista. Los seis crates están en `crates/`; `apps/desktop`
es el cliente actual (Tauri v2 + React 19), y `docs/rfc/RFC-001-refactor-grpc.md` describe el refactor
en curso (capas con bordes de compilación verificables y transporte gRPC), en estado `Proposed`.

## 2. Orden de autoridad — el real

Ante un choque del mismo nivel gana el documento que registra la enmienda con fecha y log citable.

1. `proto/architecture/v1/*.proto` — el contrato de negocio y su única fuente (`proto/README.md`).
2. `docs/rfc/RFC-001-refactor-grpc.md` y `docs/rfc/f0.2/*` para transporte, capas y grafo de crates;
   `docs/rfc/RFC-002-canonical-ir.md` para el IR, y el resto de `docs/rfc/RFC-0*.md` para el área que
   `docs/rfc/RFC-SERIES-MAP.md` §3 le asigna. Los `Proposed` mandan sobre el diseño, no autorizan
   implementar.
3. `docs/bible/DECISIONS.md` y `docs/bible/decisions/`: desde ADR-030 fila y archivo comparten
   identificador, y `ADR-001` a `ADR-007` numeran distinto que las filas: citá la ruta del archivo.
4. `odd/tasks/*.md` — `## Specs`, `## Tasks` y `## Log`, con los comandos exactos y lo medido.
5. `CONTRIBUTING.md` — las siete obligaciones y la razón de cada una.
6. `docs/PRODUCT_BOUNDARY.md` — la frontera motor/consumidor, con sus preguntas abiertas.

`docs/bible/ROADMAP.md` manda solo en fases de producto y release (`docs/rfc/RFC-SERIES-MAP.md` §6).

**Sin autoridad, aunque se lean:** `docs/ARCHITECTURE.md`, `docs/bible/DOMAIN_MODEL.md`,
`docs/bible/DETERMINISM_AND_SNAPSHOTS.md`, `docs/bible/PHASE-0*-IMPLEMENTATION-REPORT.md`,
`docs/bible/PROJECT_BIBLE.md`, `docs/bible/AGENT_GUIDE.md`, `docs/codegraph-vendored-subset.md`
(diferido, no adoptado), `docs/ENGRAM.md` (proceso, no arquitectura), `README.md`, `.atl/`,
`.codegraph/`. Lo que existe solo ahí no es vinculante: verificá en el código; si lo necesitás igual,
se convierte en propuesta (§1). Las verdades parciales están en §5.

## 3. Reglas duras para un agente

1. **Sin propuesta aprobada no se implementa.** Un diseño es un RFC en `docs/rfc/` con lugar en
   `docs/rfc/RFC-SERIES-MAP.md`; una decisión es un ADR en `docs/bible/decisions/` con su fila en
   `docs/bible/DECISIONS.md`. Autoriza el estado del documento, no un PR (`CONTRIBUTING.md` §1).
2. **El dominio es puro.** `crates/architecture-domain/Cargo.toml`: `serde` es la única dependencia
   normal, `serde_json` solo en `[dev-dependencies]`, sin reloj ni `chrono` en la API pública. El
   tiempo entra como valor, `Timestamp(u64)` en milisegundos (`.../src/time.rs`); los metadatos son
   `MetadataMap` sobre `BTreeMap` con `METADATA_SCHEMA_VERSION` (`.../src/metadata.rs`).
3. **La dirección de dependencias se verifica, no se supone.** `architecture-domain` no depende de
   ningún crate del workspace, `application` no ve `infrastructure`, `transport-grpc` ve `application`,
   `models` y `domain` (enmienda F6a, log L32) y nunca `infrastructure` ni `tauri`; `tauri` solo
   aparece en `apps/desktop/src-tauri/Cargo.toml`, y los comandos que lo prueban están en §6.
4. **El código generado no se edita y los `.proto` son la única fuente.** Rust: lo genera
   `crates/architecture-transport-grpc/build.rs` en `OUT_DIR` y no se commitea; el comando es
   `cargo build -p architecture-transport-grpc` y necesita `protoc` (acá `libprotoc 36.1`).
   TypeScript: `bun run proto:gen`, y `src/lib/grpc/generated/` SÍ se commitea; el gate es correrlo
   dos veces con `git diff --exit-code -- src/lib/grpc/generated`.
5. **Los invariantes de determinismo no se negocian:**
   `docs/bible/decisions/ADR-004-deterministic-snapshot.md`, las filas ADR-011, ADR-012, ADR-014,
   ADR-015 y ADR-029 de `docs/bible/DECISIONS.md` y `docs/bible/DETERMINISM_AND_SNAPSHOTS.md` §1. Los
   mismos bytes y configuración dan el mismo inventario, los mismos hechos y el mismo `SnapshotId`;
   BLAKE3 sobre los bytes exactos; el `SnapshotId` cubre el manifiesto completo; una instantánea
   inconsistente no se publica; el orden canónico sale de `BTreeMap`, nunca de un `HashMap`; RFC-002
   §8.12 lo extiende a metadatos: `BTreeMap`, floats finitos y versión de esquema.
6. **No commitees ni pushees ni abras un PR sin pedido explícito:**
   `docs/rfc/RFC-001-refactor-grpc.md` §13 y la restricción que registra cada `odd/tasks/*.md`.
7. **Mientras iterás, no corras cargo de todo el workspace.** Medido: `cargo test --workspace` "links
   the Tauri host, which takes many minutes in this workspace"
   (`odd/tasks/refactor-grpc-and-layering.md`, L15). Usá el `-p` del crate que tocás —por ejemplo
   `cargo test -p architecture-domain -p architecture-ir -p architecture-models`— y reportá qué
   corriste. El gate completo lo corre quien integra.

## 4. Dónde está la verdad para cada pregunta

| Pregunta | Archivo |
| --- | --- |
| Qué operación expone el contrato | `proto/architecture/v1/*.proto`; servicios y RPCs en `proto/README.md` |
| Cómo se comporta una operación | `crates/architecture-application/src/` (caso de uso y puerto) y `crates/architecture-transport-grpc/src/services/` (traducción del proto) |
| Por qué se tomó una decisión | `docs/bible/decisions/ADR-*.md` con su fila en `docs/bible/DECISIONS.md`; en la serie, `docs/rfc/RFC-00*.md` |
| Cómo se hizo un trabajo y qué se midió | `odd/tasks/<feature>.md`, la entrada del `## Log` de ese avance |
| Cómo se contribuye, se registra y se verifica | `CONTRIBUTING.md` |

## 5. Documentación que NO refleja el código

- `docs/ARCHITECTURE.md`: describe el árbol de un solo crate: capas en `src-tauri/src/domain/`,
  `.../application/`, `.../infrastructure/`, `.../models/`, `.../core/` (60-66) y comandos con
  `--manifest-path src-tauri/Cargo.toml` (179-181). Hoy es `crates/*` y `apps/desktop/src-tauri/`,
  con la capability en `apps/desktop/src-tauri/capabilities/`.
- `docs/bible/DOMAIN_MODEL.md`: el §11 ubica el código en `src-tauri/src/domain/` y el §11.2 pone
  `WarningId::from_content` en `domain/architecture/identifiers.rs`; hoy es
  `architecture_ir::identity::warning_id` (`crates/architecture-ir/src/identity.rs`). Tampoco
  documenta `MetadataMap` ni `Timestamp`.
- `docs/bible/DETERMINISM_AND_SNAPSHOTS.md`: el §1 sigue siendo el contrato normativo, pero el §10
  nombra `SnapshotId::from_manifest` y archivos previos al split
  (`domain/architecture/snapshot.rs`, `infrastructure/indexing_coordinator_tests.rs`). Hoy la
  identidad la produce `architecture_ir::identity::snapshot_id` y la consume
  `crates/architecture-infrastructure/src/indexing_coordinator.rs`.
- `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`: informe histórico del crate único; sus comandos
  (`cargo test --manifest-path src-tauri/Cargo.toml`), sus 119 tests y sus dependencias describen
  `src-tauri/`, que hoy es `apps/desktop/src-tauri/`.
- `README.md`: dice que no hay `proto` ni servidor, que `architecture-transport-grpc` es un stub y
  que el host declara dependencia directa de cuatro crates. Hoy hay cuatro `.proto` en
  `proto/architecture/v1/`, el crate tiene servicios, servidor y middleware, y el host declara cinco.
- Divergencia entre documentos citados como autoridad: DR-002 de `docs/rfc/RFC-002-canonical-ir.md` y
  la decisión 1 de `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` dan por
  movido el puerto de manifiestos a `architecture-application::ports`, pero `ManifestAdapter` sigue
  declarado en `crates/architecture-domain/src/project/mod.rs:242`.

## 6. Cómo verificar antes de decir que algo funciona

Desde la raíz. Ningún gate corre solo: no hay CI (`docs/rfc/RFC-001-refactor-grpc.md`, hallazgo H15).

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
bun run test && bun run typecheck && bun run lint

# grafo de crates (docs/rfc/f0.2/DEPENDENCY-GRAPH.md §4)
cargo tree -p architecture-domain --depth 1 -e normal          # serde y nada más
cargo tree -p architecture-ir --depth 1 -e normal              # serde, blake3, hex, thiserror
cargo tree -p architecture-application --depth 1 -e normal     # sin architecture-infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # application, models, domain; sin infrastructure ni tauri
cargo tree -p architecture-domain -i tauri                     # sin árbol: tauri no está en el grafo

# contrato generado: el Rust no se commitea, el TypeScript sí
cargo build -p architecture-transport-grpc      # genera el Rust desde proto/ (necesita protoc)
bun run proto:gen                               # regenera el TypeScript commiteado
git diff --exit-code -- src/lib/grpc/generated  # segunda corrida: tiene que quedar limpio
```

Reportá cada comando con su resultado observado; el workspace completo lo corre quien integra.
