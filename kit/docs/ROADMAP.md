# Roadmap por vertical slices

**Regla:** entregar una función que se pueda comprobar de punta a punta antes de ampliar capas. Cada fase requiere tests y evidencia; nadie debe marcar 'Hecho' por escribir un documento.

## Fase 0 — Baseline / forks / licencias

- Crear forks GitHub de `zed-industries/zed` y `codegraph-ai/CodeGraph`, fijar revisión upstream en `SOURCE_REVISIONS.txt`.
- Compilar y ejecutar tests de los proyectos sin modificaciones primero.
- Identificar requisitos del sistema, licencias Zed por crate/archivo, licencias transitorias de CodeGraph y herramientas adicionales.
- Mover documentación útil del repo Tauri anterior a archivo histórico (sin portarlo entero).
- Resolver D20 de persistencia antes de schemas de producción.
- Entregable: build reproducible + informe de licencias + inventario de crates; CI mínimo.

## Fase 1 — CodeGraph + primer contrato

- Reutilizar CodeGraph sin duplicar parser/indexador.
- Normalizar símbolos Rust/TS a ID lógico; conservar evidencia/estado.
- Exponer `OpenWorkspace` + `FindSymbols` gRPC desde un proceso CodeGraph real.
- Tests: 2 workspaces, fichero simple, exclusiones, respuesta versionada.
- Entregable: CLI/grpcurl o test cliente que consulta una clase real.

## Fase 2 — Grafo, consultas y snapshots

- `GetProjection` para módulos/clases y llamadas donde soporte.
- Full scan determinista y verificado; actualizar archivo y comparar con full rebuild.
- Deltas gRPC, recuperación de stream, overlay de buffer versionado.
- Entregable: fixture real cambia código y produce relación nueva sin inconsistencia.

## Fase 3 — Layout en Rust y diagramas GPUI

- Layout jerárquico/árbol en motor, rutas de aristas, mismo resultado para mismo snapshot.
- Tab GPUI híbrida con pan/zoom, selección, abrir símbolo.
- Vistas Project/Module/Class y filtros, expansión bajo demanda.
- Entregable: `OrderService` real navega a archivo y muestra imports/implements.

## Fase 4 — Interacción y persistencia

- Guardar nodos fijados y modo mixto; estable ante actualizaciones del índice.
- Rename seguro desde diagrama mediante LSP/Zed, vista previa de diff y aprobación.
- Resync UI/snapshots, Undo cuando lo respalde editor, indicadores de análisis parcial.
- Entregable: rename multiarchivo probado con tests y sin pérdida de posiciones innecesaria.

## Fase 5 — Gentle Shell RPC + ACP/MCP

- Integrar `gentle-shell --mode rpc` siguiendo referencia `gentle-shell-gpui`; respetar perfiles reales.
- Mantener ACP y usar herramientas MCP del motor (preferir rutas actuales `codegraph_*` cuando sirvan).
- Contexto progresivo sin duplicar Engram; permisos y diff.
- Entregable: agente encuentra método por MCP, propone plan y modificación aprobada, test y reindex.

## Fase 6 — Rendimiento, pulido y beta

- Benchmark 100/1k/10k/50k nodos, memoria, indexado incremental, layout, GPU y culling.
- Errores, accesibilidad, atajos, UI de diagnóstico, instaladores por plataforma.
- Documentación, contribuciones upstream y compatibilidad de forks.

## Fase 7 — Análisis profundo (V2+)

- CFG, rutas condicionales, dataflow, simbolismo interprocedural; evidencia y pruebas por lenguaje.
- Complejidad ciclomática reutilizada; Big-O solo cuando derivable y con supuestos.
- Edición estructural ampliada mediante refactorizaciones especializadas y revisión.

## No-go gates

No desplegar o publicar una fase si rompe aislamiento de workspaces, oculta relaciones no resueltas, permite edición no autorizada, degrada la indexación incremental frente al rebuild o introduce dependencias no aprobadas.
