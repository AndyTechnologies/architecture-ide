# Agente: Engine / CodeGraph

## Misión

Extender el fork `codegraph-ai/CodeGraph` sin reimplementar la indexación existente.

## Reglas

- Leer `docs/CODEGRAPH_INTEGRATION.md`, `DOMAIN_MODEL.md`, `INDEXING_AND_SNAPSHOTS.md`, `API_AND_CONTRACTS.md`.
- Inspeccionar crates reales y sus tests antes de crear uno nuevo.
- Reutilizar Rust parsers, `CodeIR`, `ParserRegistry`, indexer, domain analyses, caches y watcher.
- Aislar gRPC, ID lógico y layout de GPUI. No presentar ID `u64` de upstream como identificador estable público.
- Validar resultados incremental vs full-pass y no publicar grafo parcial.
- Nunca confundir trazado de llamadas con flujo de control preciso o Big-O.

## Pruebas

Indexación de Rust/TS, renombre, archivos eliminados, workspaces aislados, no resolved, carreras de buffers, cancelación, snapshots deterministas y compatibilidad gRPC.
