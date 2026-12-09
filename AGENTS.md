# AGENTS.md — cómo trabajar en architecture-ide

## 1. Qué es este proyecto

`architecture-ide` es un IDE de escritorio cuyo producto es el motor, no el editor: analiza el código
fuente de un workspace y deriva arquitectura desde evidencia —descubrimiento, hashing BLAKE3 de los
bytes exactos, snapshots verificados, identidades derivadas del contenido, IR canónico, resolución—
para proyectarla en vistas físicas y lógicas por nivel de proyecto y de módulo (`README.md`;
`docs/rfc/RFC-SERIES-MAP.md` §2). Se descubre desde el AST y el CST, no se adivina: el motor es local,
en Rust, sin LLM ni APIs externas, y determinista. Los seis crates están en `crates/`; `apps/desktop`
es el cliente actual (Tauri v2 + React 19), que arranca el servidor gRPC del motor y todavía consume
el negocio por IPC de Tauri; `docs/rfc/RFC-001-refactor-grpc.md` describe ese refactor (capas con
bordes de compilación verificables y transporte gRPC), aceptado el 2026-12-07 para F1–F7 y sin
autorizar F8–F12, y F8/F9 son las fases que faltan para que el cliente hable gRPC y el IPC de negocio
se retire. La frontera no cambia con eso:
**el producto es el motor; la interfaz es un consumidor entre varios posibles**
(`docs/PRODUCT_BOUNDARY.md`). Qué de todo eso está implementado y qué no, en `README.md`,
«Estado actual»: este archivo no repite ese estado.

## 2. Orden de autoridad — el real

Ante un choque del mismo nivel gana el documento que registra la enmienda con fecha y log citable.

1. `proto/architecture/v1/*.proto` — el contrato de negocio y su única fuente (`proto/README.md`).
2. `docs/rfc/RFC-001-refactor-grpc.md` y `docs/rfc/f0.2/*` para transporte, capas y grafo de crates;
   `docs/rfc/RFC-002-canonical-ir.md` para el IR, y el resto de `docs/rfc/RFC-0*.md` para el área que
   `docs/rfc/RFC-SERIES-MAP.md` §3 le asigna. RFC-001 está `Accepted` para F1–F7 y su autoridad llega
   hasta ahí (`docs/rfc/RFC-001-refactor-grpc.md` §13.5); los `Proposed` mandan sobre el diseño y no
   autorizan implementar. `docs/rfc/RFC-006-consumer-agnostic-contract.md` existe también como
   `Proposed` y **no** es uno de los cuatro documentos de la serie: el mapa no le asigna área (§5), así
   que se lee como propuesta del consumidor, nunca como autoridad de un área.
3. `docs/bible/DECISIONS.md` y `docs/bible/decisions/`: desde ADR-030 fila y archivo comparten
   identificador, y `ADR-001` a `ADR-007` numeran distinto que las filas: citá la ruta del archivo.
   **El vocabulario de capas** —qué crate vive en cada capa y qué dirección se permite— es de
   `docs/LAYERS.md` §2 y §3 (hoy en la PR #39). Ese documento no posee aristas: las aristas siguen
   siendo de RFC-001 §6.2, ADR-031 y `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3, y su §7 dice cómo se
   citan las dos cosas por separado.
4. `odd/tasks/*.md` — `## Specs`, `## Tasks` y `## Log`, con los comandos exactos y lo medido.
5. `CONTRIBUTING.md` — las siete obligaciones y la razón de cada una.
6. `docs/PRODUCT_BOUNDARY.md` — la frontera motor/consumidor, con sus preguntas abiertas.
7. `docs/WAY-OF-WORKING.md` — el flujo: issue declarado, consenso, una rama por issue y el PR que lo
   cierra; las mecánicas del store son de `docs/ENGRAM.md`. Es **proceso, no arquitectura**: manda en
   cómo se trabaja, no sobre el contrato ni sobre la serie de RFCs.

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
   ningún crate del workspace, `application` no ve `infrastructure`, `transport-grpc` ve `application`
   y `domain` (enmienda F6a, log L32; la arista a `models` se retiró el 2026-12-09, issue #40/Q1) y
   nunca `infrastructure` ni `tauri`; `tauri` solo aparece en `apps/desktop/src-tauri/Cargo.toml`, y
   los comandos que lo prueban están en §6. El mapa por capa y la regla general están en
   `docs/LAYERS.md` §2 y §3, con un gate por regla en su §4.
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
| En qué capa vive una crate y qué dirección de dependencia se permite | `docs/LAYERS.md` §2 (mapa crate → capa) y §3 (regla); las aristas, en RFC-001 §6.2, ADR-031 y `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 |
| Cómo se contribuye, se registra y se verifica | `CONTRIBUTING.md` |

## 5. Documentación que NO refleja el código

Estos documentos se leen, no se citan como decisión. Lo que existe solo ahí no es vinculante:
verificá en el código (§2). `README.md` quedó reconciliado con el árbol el 2026-12-07 —dice qué está
implementado, en progreso y planificado— y por eso ya no aparece en esta lista; lo que sigue sí está
desfasado.

- `docs/ARCHITECTURE.md`: describe el árbol de un solo crate: capas en `src-tauri/src/domain/`,
  `.../application/`, `.../infrastructure/`, `.../models/`, `.../core/` (77-81, bajo «Backend
  Responsibilities») y comandos con `--manifest-path src-tauri/Cargo.toml` (195-198, 201 y 432-435). Hoy es `crates/*` y `apps/desktop/src-tauri/`,
  con la capability en `apps/desktop/src-tauri/capabilities/`.
- `docs/bible/DOMAIN_MODEL.md`: el §11 ubica el código en `src-tauri/src/domain/` y el §11.2 pone
  `WarningId::from_content` en `domain/architecture/identifiers.rs`; hoy es
  `architecture_ir::identity::warning_id` (`crates/architecture-ir/src/identity.rs`). Tampoco
  documenta `MetadataMap` ni `Timestamp`.
- `docs/bible/DETERMINISM_AND_SNAPSHOTS.md`: el §1 sigue siendo el contrato normativo, pero el §10
  nombra `SnapshotId::from_manifest` y archivos previos al split
  (`domain/architecture/snapshot.rs`, `infrastructure/indexing_coordinator_tests.rs`). Hoy la
  identidad la produce `architecture_ir::identity::snapshot_id` y la consume
  `crates/architecture-infrastructure/src/indexing_coordinator.rs`. Su banner de cabecera (`:12-15`)
  todavía da el traslado del puerto de manifiestos por abierto, citando
  `crates/architecture-domain/src/project/mod.rs:242`, que ya no existe; se hizo el 2026-12-08, y está
  registrado en el punto 1 de la sección siguiente.
- `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`: informe histórico del crate único; sus comandos
  (`cargo test --manifest-path src-tauri/Cargo.toml`), sus 119 tests y sus dependencias describen
  `src-tauri/`, que hoy es `apps/desktop/src-tauri/`.

### Contradicciones entre documentos y código

Una contradicción sin nombre es una trampa; con nombre es deuda. Para cada una: el hecho, el documento
que dice otra cosa, la evidencia, y qué hace un agente hoy. En todas **manda el código**. Ninguna se
resuelve editando el documento desde acá: cambiarlo es una decisión de su dueño, no una corrección de
documentación (`CONTRIBUTING.md` §1). Dos de las cinco se cerraron el 2026-12-08 —la 1 y la 5— y
quedan anotadas con su resolución, porque el documento que decía otra cosa sigue sin corregir.

1. **El puerto de manifiestos salió del dominio: cerrada el 2026-12-08, log L37.** Lo que quedaba
   registrado acá —`ManifestAdapter` y `ManifestRegistry` declarados en
   `crates/architecture-domain/src/project/mod.rs:242`— ya no es cierto: el puerto está en
   `crates/architecture-application/src/ports.rs:221`, el registro en
   `crates/architecture-infrastructure/src/manifest.rs:436` y los cuatro adaptadores que lo
   implementan en el mismo archivo: `:10` (`CargoManifestAdapter`), `:157` (`NpmManifestAdapter`),
   `:274` (`PnpmManifestAdapter`) y `:358` (`TsConfigManifestAdapter`).
   `crates/architecture-domain/src/lib.rs` reexporta del módulo `project` solo los modelos:
   `DependencyKind`, `ManifestInputs`, `Package`, `PackageDependency`, `Project` y `ProjectKind`.
   **Hoy manda el código con su enmienda**: DR-002 (`docs/rfc/RFC-002-canonical-ir.md` §14.2/§14.3) y la decisión 1 de
   `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` describen el árbol que
   hay, y `architecture-application::ports` declara los cinco puertos técnicos. El único texto que
   sigue desactualizado es el banner de `docs/bible/DOMAIN_MODEL.md:12-15`.

2. **La fila ADR-031 del registro contradice a su propio archivo.** Hecho:
   `apps/desktop/src-tauri/Cargo.toml:22-29` declara cinco crates del workspace
   —`architecture-models`, `architecture-domain`, `architecture-infrastructure`,
   `architecture-application` y `architecture-transport-grpc`—, `architecture-ir` llega solo de forma
   transitiva, y `crates/` tiene seis crates de librería. `docs/bible/DECISIONS.md:37` dice "Five
   library crates plus a desktop host" y le pone estado `Proposed`; el archivo
   `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md:3` dice
   `Accepted with amendments (2026-12-08)` y su cabecera ya corrigió el "depends on all six": *"the
   'six crates' half stands and the 'depends on all six' half is false. `apps/desktop` declares
   **five** path dependencies"*. Las filas vecinas ADR-030 a ADR-034 también dicen `Proposed`, así
   que el desfase parece del registro entero y no de esta fila sola. **Hoy manda el código**: seis
   crates de librería y cinco dependencias directas del host. La fila correcta existió —`Six library
   crates plus the desktop host; the host declares five direct path dependencies`, con estado
   `Accepted with amendments`— y el merge `743bbd9a` la revirtió; se recupera de `f7b12675`. Falta que
   su dueño la vuelva a aplicar.

3. **`architecture-transport-grpc` también nombra el dominio.** Hecho:
   `crates/architecture-transport-grpc/Cargo.toml` declara `architecture-domain` además de
   `application` y `models`. Decía otra cosa: la tabla de aristas de
   `docs/rfc/RFC-001-refactor-grpc.md` §6.2, que listaba solo `application` y `models`. La enmienda se
   registró primero fuera del RFC, en `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 (fila de tabla y tabla de
   enmiendas) y en el log L32, porque `docs/rfc/RFC-SERIES-MAP.md` §5.5 prohíbe reescribir el RFC en su
   lugar y solo su dueño lo enmienda. **Hoy manda el código con su enmienda**: `application`, `models`
   y `domain`; nunca `infrastructure` ni `tauri`. El propio RFC-001 la registra desde el 2026-12-07
   (§6.2, enmienda fechada con el log L32): documento y código coinciden y la contradicción queda
   cerrada. **Actualizado el 2026-12-09:** la arista a `models` que esta entrada daba por declarada se
   retiró (issue #40, Q1), así que hoy el manifiesto declara `application` y `domain`.
4. **La autorización que habilitó F1..F7 no estaba escrita en ningún documento, y se cerró el
   2026-12-07.** Hecho: el árbol contiene F1..F7 —seis crates, el servidor gRPC y el host que lo
   arranca— y `odd/tasks/refactor-grpc-and-layering.md` registra cada slice con sus comandos y sus
   resultados. Decían otra cosa: `CONTRIBUTING.md` §1 y la cabecera de
   `docs/rfc/RFC-001-refactor-grpc.md`, que sostenían que `Proposed` no autoriza implementar, y la
   decisión 4 de L3, que solo autorizaba F0.2 "with no code change". **Resuelto**: ese RFC pasó a
   `Accepted` para F1–F7 y su §13 es ahora el registro de autorización —el asiento de cada slice, los
   cinco puntos donde esa cadena es delgada (§13.4) y la aceptación misma (§13.5), que excluye
   F8–F12—. Lo que queda es más pequeño que lo que había: ningún asiento del log cita el `S#`/`D#` que
   implementa, así que la autorización existe y la cadena de cita desde el log sigue sin cerrarse.
5. **RFC-006 ya tiene área asignada; falta su aceptación.** Hecho:
   `docs/rfc/RFC-006-consumer-agnostic-contract.md:3` lo deja en `Proposed`, así que no autoriza
   ningún cambio de `.proto`. Lo que cambió el 2026-12-08: `docs/rfc/RFC-SERIES-MAP.md` lo nombra en
   §2 (`:26` y `:44`) y su §3 (`:78`) le asigna área —"wire-contract shape of any operation a consumer
   can call"—, así que el hueco que este mapa registraba ya no existe. **Hoy manda el contrato
   actual**: RFC-006 no habilita ningún cambio de `.proto` mientras su cabecera diga `Proposed`; falta
   solo su aceptación.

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
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # application y domain; sin models, sin infrastructure ni tauri
cargo tree -p architecture-domain -i tauri                     # exit 1: "package ID specification 'tauri' did not match any packages" — no está en el grafo del dominio

# contrato generado: el Rust no se commitea, el TypeScript sí
cargo build -p architecture-transport-grpc      # genera el Rust desde proto/ (necesita protoc)
bun run proto:gen                               # regenera el TypeScript commiteado
git diff --exit-code -- src/lib/grpc/generated  # segunda corrida: tiene que quedar limpio
```

Reportá cada comando con su resultado observado; el workspace completo lo corre quien integra.
