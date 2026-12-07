# CodeGraph: subconjunto vendorizado en lugar de fork completo

> **Estado: propuesta, no ratificada.** Enmienda a `D19` del kit
> (`kit/docs/DECISIONS.md`), que hoy dice *"fork de CodeGraph como base del motor, no crate
> inyectado ni segundo servidor sin modificaciones"*. Hasta que se ratifique como decisión, esto
> es análisis con evidencia, no autoridad. Fecha de la revisión pública: **2026-12-06**.
> **Verificado por build el 2026-12-07** — ver "Verificación ejecutada".

> **Decisión: diferido, no adoptado (2026-12-07).** El owner y el colaborador decidieron no
> vendorizar CodeGraph por ahora y mantener el pipeline canónico como único camino de
> extracción. Este documento queda como **análisis histórico**, no como trabajo pendiente.
> El spike que ejecutó las afirmaciones de build que aquí solo se leyeron, y que las corrigió,
> está en [`docs/rfc/f0.2/CODEGRAPH-COMPILATION-SPIKE.md`](rfc/f0.2/CODEGRAPH-COMPILATION-SPIKE.md).

## Pregunta

El objetivo real del motor no es "tener CodeGraph": es **extraer el grafo del proyecto en el que
se trabaja** para no reescribir esa lógica. Si eso es todo, ¿qué parte del producto hace falta y
cuál se puede descartar?

## Cómo se verificó

Repositorio público `codegraph-ai/CodeGraph` (rama `main`, commit `ae4b2e5`): lectura de
`Cargo.toml`, de los manifests de cada crate, de `LICENSE`/`NOTICE` y búsqueda de los símbolos de
resolución. **No se clonó ni se compiló**: esta máquina no tiene toolchain Rust (`cargo`, `rustc`,
`~/.cargo`, `~/.rustup` no existen). Toda afirmación de build es lectura de manifests, no resultado
de compilación. Ver "Qué falta verificar".

## Hallazgo 1 — La resolución no está en los parsers, está en el servidor

```
crates/codegraph-server/src/watcher.rs::resolve_cross_file_imports(graph: &mut CodeGraph)
  Fase 2: unresolved_calls  → Calls
  Fase 3: unresolved_type_refs → References
  + resolve_inherited(...)
crates/codegraph-server/src/parser_registry.rs      # wiring extensión → parser
```

Los parsers sólo **registran** lo no resuelto (`codegraph-rust/src/mapper.rs` →
`with("unresolved_calls", …)`). Quien convierte eso en aristas es `codegraph-server`.

**Consecuencia:** descartar el servidor deja parsing por archivo y un grafo sin relaciones. Las dos
piezas que producen las relaciones hay que **llevarlas** igual, aunque sea el binario lo que no
queramos.

Medido en el código, no estimado: `resolve_cross_file_imports` ocupa `watcher.rs:377-649`
(272 líneas) y usa únicamente `codegraph::{CodeGraph, NodeId, NodeType, EdgeType, Direction,
PropertyMap}` más la función libre `symbol_weight` (`watcher.rs:692-705`, 14 líneas, sólo lee
propiedades del nodo). Barrido del cuerpo completo buscando `crate::`, `self.`, `GraphUpdater::`,
`MemoryManager`, `QueryEngine`, `ParserRegistry`, `EmbedQueue`, `SymbolIndex`: **cero
coincidencias**. Los `use crate::` del archivo pertenecen al struct `GraphUpdater`, no a esta
función. Son ~290 líneas extraíbles, no medio servidor.

## Hallazgo 2 — El corte de crates es limpio

| Crate | Depende de (workspace) | Binario |
|---|---|---|
| `codegraph` (grafo, índices, queries) | **ninguno** | no |
| `codegraph-parser-api` | `codegraph` | no |
| 38 parsers de lenguaje | `codegraph` + `parser-api` | no |
| `codegraph-memory` | ninguno (RocksDB + embeddings) | no |
| `codegraph-server` | todos, incluido `memory` | **sí** |
| `codegraph-harness` | `codegraph-server` | sí |

No existe arista inversa grafo/parsers → servidor. `cargo build -p codegraph -p codegraph-rust` no
arrastra el servidor (conclusión de manifests, no build ejecutado).

## Hallazgo 3 — RocksDB es opcional

```toml
# crates/codegraph/Cargo.toml
[features]
default = ["rocksdb-backend"]
rocksdb-backend = ["dep:rocksdb"]
```

`default-features = false` lo elimina; `MemoryBackend` es incondicional. Sólo `codegraph-memory`
exige RocksDB de forma no opcional (junto con `ort`/`fastembed`).

**Consecuencia sobre `D09`/`D20`:** la premisa de que adoptar CodeGraph obliga a RocksDB y por eso
la persistencia queda bloqueada es **falsa para el subconjunto de extracción**. La decisión de
persistencia sigue abierta, pero deja de estar forzada por el motor.

## Hallazgo 4 — Upstream no resuelve manifests; el prototipo sí

Búsqueda de resolución por manifiestos/aliases (`tsconfig`, `go.mod`, `package.json`,
`pnpm-workspace.yaml`): **no encontrada**. La resolución de CodeGraph es por nombre de símbolo, no
consciente del sistema de build.

El prototipo (Fase 1, ya en `main`) descubre `Cargo.toml`, `package.json`, `pnpm-workspace.yaml` y
`tsconfig.json`. En esa área concreta, **el prototipo hace más que el upstream**.

## Hallazgo 5 — La licencia permite el uso previsto

- `LICENSE`: Apache-2.0 verbatim, © 2025-2026 Andrey Vasilevsky.
- `NOTICE`: presente, 227 bytes, atribución estándar.
- "Pro" **no** es una cláusula legal: agrega 27 herramientas (17 analizadores de seguridad) y
  `extra-languages`. La comunidad incluye 42 herramientas y los 38 parsers.

Nada de lo necesario para extraer el grafo queda detrás de Pro. Conservar `LICENSE` y `NOTICE` es
obligatorio al vendorizar.

## Hallazgo 6 — Depender de crates.io no es viable

| Crate | Repo (`ae4b2e5`) | crates.io |
|---|---|---|
| `codegraph` | 0.21.2 | 0.2.0 |
| `codegraph-typescript` | 0.4.2 | 0.3.2 |
| `codegraph-server` | 0.21.2 | **no publicado** |

La opción "dependencia" daría una API de febrero 2026 y sin la resolución. La salida práctica es
vendorizar o depender por git con commit fijado.

## Propuesta

**Vendorizar cuatro piezas, no forkear el producto:**

1. `crates/codegraph` — con `default-features = false` (sin RocksDB).
2. `crates/codegraph-parser-api` + sólo los parsers de los lenguajes en uso.
3. `watcher.rs::resolve_cross_file_imports` + `parser_registry` — copiados de `codegraph-server`,
   que es donde vive la conversión de referencias no resueltas en aristas.
4. Los adaptadores de manifiestos propios (los de Fase 1), que upstream no tiene.

**Pin:** commit `ae4b2e54fc8ce1c074523943fc750b20f68bf8aa` (0.21.2), no el tag `v0.21.0`, que está
seis semanas y dos releases detrás.

**Sin `codegraph-memory`**, salvo que se adopte explícitamente su stack de embeddings.

## Consecuencias

| Decisión | Efecto |
|---|---|
| `D19` (fork) | Se revisa: fork completo → subconjunto vendorizado. Sigue siendo "no crate inyectado" |
| `D18` (reutilizar CodeGraph) | Sin cambios: se sigue reutilizando, menos superficie |
| `D09` / `D20` (persistencia) | Desbloqueadas de facto: RocksDB deja de ser obligatorio |
| `D07`/`D08` (resolución LSP/manifiestos) | Upstream no cubre manifiestos: la capa propia no es opcional |
| `D10` (indexación incremental) | El watcher del servidor no viene; la incrementalidad propia (hashes BLAKE3 + snapshots) pasa a ser requisito, no mejora |

## Riesgos

- **Madurez**: 179 stars, un solo mantenedor, último push 2026-11-15, 8 issues abiertos, muchos
  commits co-autorados por IA. Vendorizar y pinear no es opcional.
- **Sin `rust-version`** en `[workspace.package]`; `rust-toolchain.toml` fija `1.94.1`.
- Copiar `resolve_cross_file_imports` desde el servidor crea deuda con upstream: cada release puede
  mover ese código. Hay que aislarlo tras una frontera propia y documentar el parche.

## Verificación ejecutada (2026-12-07)

Entorno: Rust **1.94.1** instalado por rustup (el que fija `rust-toolchain.toml`), GCC 16.2.1,
clon en `ae4b2e5`. Reproducible:

```bash
# una línea en crates/codegraph/Cargo.toml: default = ["rocksdb-backend"]  →  default = []
cargo build -p codegraph -p codegraph-parser-api -p codegraph-rust -p codegraph-typescript
```

| Comprobación | Resultado |
|---|---|
| Build del subconjunto | **OK en 12,61 s** (sólo 1 warning de import sin usar en `codegraph-typescript`) |
| `rocksdb` en el árbol de dependencias | **0** |
| `codegraph-server` en el árbol | **0** |
| Artefactos producidos | `libcodegraph.rlib` 10,8 MB · `libcodegraph_rust.rlib` 5,2 MB · `libcodegraph_typescript.rlib` 5,4 MB · `libcodegraph_parser_api.rlib` 1,9 MB |

### Coste de integración descubierto

Los 38 parsers declaran `codegraph.workspace = true` **sin** `default-features = false`, así que
heredan `default = ["rocksdb-backend"]` por su arista de dependencia. Consecuencia práctica:

- `--no-default-features` **no alcanza**: desactiva las features del paquete seleccionado como raíz,
  pero las features que un parser habilita sobre `codegraph` ganan por unificación. Verificado: con
  el flag, el build seguía compilando `librocksdb-sys`.
- **Sí alcanza** cambiar `default = []` en `crates/codegraph/Cargo.toml`. Un cambio de una línea, sin
  tocar ningún manifest de parser.

### Hallazgo colateral

`librocksdb-sys 0.16.0+8.10.0` **no compila con GCC 16.2.1** (`c++` falla en
`rocksdb/trace_replay/trace_record.cc`). Es decir: hoy tampoco se puede compilar `codegraph-server`
completo en este entorno, con su stack de RocksDB. Refuerza la elección del subconjunto.

## Qué sigue sin verificar

1. **Rendimiento y tamaño de indexación** del subconjunto contra un proyecto real, comparable contra
   el `codegraph` instalado (`@colbymchenry/codegraph` 1.6.0, Node + SQLite). No se midió.
2. **Calidad de la resolución** copiada: que produzca las mismas aristas que el servidor completo
   sobre un mismo proyecto. Requiere portar la función + `symbol_weight` a un crate propio y
   comparar. No se hizo.

## Criterio de aceptación

El subconjunto produce, para un proyecto real, un grafo con nodos y aristas **resueltas**, con
provenance y orden determinista, sin compilar `codegraph-server`, y reproducible con un comando en
un entorno limpio. Si no se cumple, se vuelve a fork completo (`D19` original).
