# odd/tasks/rfc-004-resolucion-grafo.md

MVP/F3 — RFC-004: resolución y grafo poblado.

## Specs

S1. Objetivo de la issue #25: "El grafo se puebla desde hechos y las referencias se resuelven a aristas reales, consultables por RPC." (issue #25, §Alcance)

S2. Criterio de terminado (issue #25): "RFC-004 aprobado. Un workspace real produce un grafo con nodos y aristas derivados de código, no de fixtures. `graph_service` deja de devolver `InvalidState("not implemented yet")` y responde por RPC. Los cinco estados de resolución del dominio tienen semántica decidida y probada."

S3. Verificación (issue #25): `cargo test -p architecture-infrastructure -p architecture-transport-grpc` y `cargo run -p architecture-transport-grpc --example smoke` (opcional).

S4. Nodos del MVP (confirmado por el usuario, sesiones de grill-me): los 8 `NodeKind` existentes en `architecture-domain` — Workspace, Project, Package, Directory, File, Module, ExternalDependency, Symbol. `Symbol` es reciente (PR de luis, algunos RFC no lo contemplan) pero está en el domain.

S5. Aristas del MVP (confirmado por el usuario): `Contains`, `Imports`, `Implements`, `Declares` (core, emitiables ya) + `Calls`, `Creates` (core, habilitados por esta issue mediante resolución) + `DependsOn`, `Extends` (extendido que entra en el MVP por decisión del usuario).

S6. Aristas fuera del MVP: `References`, `Composes`, `DelegatesTo`, `Emits`, `SubscribesTo`.

S7. `graph_service` stub actual: `crates/architecture-application/src/application.rs:276-298` devuelve `InvalidState("not implemented yet")` en `get_graph_projection` y `get_full_graph`.

S8. `ResolutionStatus` (domain, `architecture/edge.rs:87-98`): 5 estados ya existen — `Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported`.

S9. Dependencia de capas (`docs/LAYERS.md`, RFC-002 §7.2): la implementación del frontend/grafo vive en `architecture-infrastructure`; el port en `architecture-application::ports`; no hay parser fuera de Infrastructure; `architecture-ir` no depende de parser ni de workspace crate.

## Tasks

T1. Escribir RFC-004 (`docs/rfc/RFC-004-resolucion-y-grafo-poblado.md`) con los 5 estados de resolución, el conjunto de nodos y aristas del MVP (S4-S6), y el contrato de resolución. Route: writer. Commit: `9cefde2`.

T2. Implementar `graph_service` en `crates/architecture-application/src/application.rs` — `get_graph_projection` y `get_full_graph` dejan de devolver `InvalidState("not implemented yet")` y consultan el repositorio de grafo real (petgraph vía `repositories`). Route: writer. Commit: `9cefde2`.

T3. Crear servicio RPC de graph en `crates/architecture-transport-grpc/src/services/graph.rs` siguiendo el patrón de `indexing.rs`, y registrarlo en `lib.rs`. Route: writer. Commit: `9cefde2`.

T4. Conectar el grafo para que un workspace real produzca nodos y aristas derivados de código del repositorio (backend y crates Rust), no de fixtures. Route: writer. Commit: `9cefde2`.

T5. Probar los 5 estados de resolución (`Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported`) con semántica decidida y tests. Route: writer. Commit: `9cefde2`.

T6. Ejecutar `cargo test -p architecture-infrastructure -p architecture-transport-grpc` y verificar verde. Route: verify. Commit: `9cefde2` (verificación incluida en el slice).

T7. Crear el ejemplo `smoke` de `cargo run -p architecture-transport-grpc --example smoke` si no existe, y verificar. Route: writer. Commit: `9cefde2`.

## Slice boundary

Commit `9cefde2` (feat/issue-25-resolucion-grafo) abarca T1-T7 completas con 2297 authored líneas (excluyendo lock files), superando el umbral de ~400 líneas por slice. Toda la implementación, tests y docs van en un solo slice de entrega. Al publicar, elegir la forma de entrega (un PR o PRs apilados) respetando la regla GH013 (no merge local + push directo a main protegida).

## Log

L1. Usuario: "vale, con un matiz, Symbol se introdujo por luis en una pr, representa un cambio en lo que teniamos pensado. Por eso algunos RFC no lo contemplan, pero DependsOn and Extend si deben entrar en el MVP." (confirmación de nodos y aristas del MVP)

L2. Usuario: "si." (confirmación final de la lista de nodos y aristas para el MVP)

L3. Commit `9cefde2` en `feat/issue-25-resolucion-grafo`: T1-T7 completas, 14 hashes C3 recalculados, `cargo check`/`clippy`/`test`/`check-docs` todos verdes. Slice boundary registrado (2297 líneas, excede ~400).
