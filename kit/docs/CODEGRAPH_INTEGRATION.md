# Integración del fork CodeGraph — guía de ingeniería

**Proyecto elegido:** https://github.com/codegraph-ai/CodeGraph (`codegraph-ai`, no confundir con `colbymchenry/codegraph` usado en otras configuraciones Gentle).

## Qué conservar

- `crates/codegraph`: API de grafo, backend RocksDB / MemoryBackend, índices de adyacencia, query builders.
- `crates/codegraph-parser-api`: `CodeParser`, `CodeIR`, tipos de entidades y relaciones.
- Parsers por lenguaje (`codegraph-rust`, `codegraph-typescript`, etc.) y su ParserRegistry.
- `crates/codegraph-server`: indexer, watcher, análisis, MCP/LSP, estados de indexación, consultas existentes.
- Tests de integración y harness; no borrar funciones porque el IDE inicial no las use.

## Qué añadir

1. Frontera lógica `architecture-core` sin tipos de transporte.
2. RPC gRPC+Protobuf desde el mismo servidor; preferir un crate delgado si facilita pruebas.
3. IDs públicos estables y normalización de entidades/provenance.
4. Snapshots/versiones con commit seguro; respeto a buffers de Zed sin guardar.
5. Proyecciones tipadas de grafo; layouts jerárquicos/árbol en Rust.
6. Diagnósticos claros de relaciones no resueltas; métricas de latencia y precisión.
7. Herramientas MCP de arquitectura sobre las mismas consultas, no una nueva copia del grafo.

## APIs verificadas en fuente

- `CodeParser::{parse_file, parse_source}`; inserta información en `CodeGraph` y devuelve `FileInfo`.
- `CodeGraph::{nodes_iter, get_node, in_memory, open}`.
- `IndexState` persiste hashes de archivos para omitir archivos sin cambios.
- `GraphUpdater::update_files` procesa lotes con el grafo mutable.
- `backend.rs` maneja `did_open`, `did_change`, `did_save` con sincronización completa del buffer.
- `codegraph-server/src/mcp/tools.rs` tiene perfiles `Core`, `Graph`, `Memory`.
- `codegraph-server/src/mcp/engine.rs` tiene un modo multiproyecto por socket (aprovechar ideas, pero comprobar la adaptación al ciclo de vida del IDE).

## Alertas técnicas

- IDs internos numéricos monotónicos no satisfacen identidad lógica persistente.
- Hay `HashMap` y `HashSet`: iteración no determinista; ordenar antes de asignar identidades o publicar proyecciones.
- El indexador usa FNV-1a para detección rápida; ese hash no garantiza por sí mismo identidad fuerte del snapshot. Mantener una estrategia explícita de hashing criptográfico de contenido (p. ej. BLAKE3, sujeto a aprobación de dependencia) cuando sea necesario.
- Actualizaciones mutables deben pasar por etapa candidata/verificada antes de publicarse a lectores.
- LSP `did_change` acepta texto completo: no confundir con incrementalidad por subárbol de Tree-sitter.
- Funciones avanzadas de seguridad / dataflow pueden ser Pro; no copiar módulos no licenciados.
- Revisar compatibilidad del fork con nuevas versiones upstream y perfiles de idioma.

## Estrategia de contribución

Preferir cambios aislados, con módulos del fork y puentes explícitos; upstream changes no deben sobrescribir los contratos de Architecture IDE. Documentar cada parche estructural sobre CodeGraph; conservar `LICENSE`, `NOTICE` y atribuciones.

## Primera integración end-to-end

1. Fork CodeGraph y compilar sin cambios.
2. Extraer del grafo clase/método real TS/Rust y una relación confirmada.
3. Exponer `GetProjection` por gRPC con IDs lógicos.
4. Generar layout jerárquico/árbol estable sobre proyección, sin GPUI.
5. Consumir en fork Zed y navegar al archivo.
6. Modificar buffer, detectar versión nueva, ver actualización sin cambios obsoletos.

## Condición de éxito

La información derivada de CodeGraph coincide con el código; no se modifica la fuente; el motor atiende más de un workspace sin fugas cruzadas; reiniciar el engine no rompe el contrato público; Agent MCP y GPUI consultan la misma revisión.
