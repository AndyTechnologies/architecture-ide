# Backlog técnico inicial — tickets sugeridos

## Epic E0: infraestructura

- E0.1 [P0] Fork Zed y CodeGraph; fijar commits/versión y licencia; documentar build en Linux.
- E0.2 [P0] CI fmt/clippy/tests en fork CodeGraph sin regresiones.
- E0.3 [P0] Validar dependencias `tonic`, `prost` y herramienta de generación Protobuf antes de incorporarlas.

## Epic E1: engine y contratos

- E1.1 [P0] Definir `StableSymbolId` y manejo de identidad con fixtures Rust/TS.
- E1.2 [P0] Primer servidor gRPC en mismo proceso CodeGraph con `OpenWorkspace`/`FindSymbols`.
- E1.3 [P0] Proyección de clases con relaciones `Contains`, `Implements`, `Extends` y evidencia.
- E1.4 [P1] `WatchGraph` con snapshot/revision/resync.
- E1.5 [P1] Indexación overlay de buffers, versión y tests de carrera.
- E1.6 [P1] Layout jerárquico determinista por motor con anchors.

## Epic E2: interfaz Zed

- E2.1 [P0] Cliente gRPC y ciclo de vida del proceso engine.
- E2.2 [P0] Tab GPUI simple con una proyección real y selección.
- E2.3 [P0] Ir a símbolo desde nodo y seleccionar nodo desde editor.
- E2.4 [P1] Pan/zoom, agrupación, culling y modo de detalle.
- E2.5 [P1] Guardar posición manual con confirmación final gRPC.
- E2.6 [P1] Rename seguro vía Zed/LSP con diff y tests.

## Epic E3: agentes

- E3.1 [P1] Investigar `pi-rpc`: funciones necesarias, errores y versiones.
- E3.2 [P1] Integrar sesión Gentle Shell sin duplicar perfiles/memoria.
- E3.3 [P1] Herramientas MCP de grafo con límites y provenance.
- E3.4 [P1] ACP para otros agentes y pruebas reales de permisos.
- E3.5 [P1] Contexto progresivo sin inyección redundante.

## Epic E4: extensión futura

- E4.1 [P2] CFG per-function con tests y cobertura por idioma.
- E4.2 [P2] Taint/dataflow con límites y evidencia.
- E4.3 [P2] Complejidad asintótica condicionada a supuestos.

Cada ticket debe declarar alcance, precondiciones, archivos afectados, pruebas y criterios de aceptación, usando `agents/templates/task.md`.
