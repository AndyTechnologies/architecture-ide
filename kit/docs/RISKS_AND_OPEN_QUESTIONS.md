# Riesgos, preguntas abiertas y mitigación

| Riesgo | Impacto | Mitigación |
|---|---|---|
| Actualizar forks Zed/CodeGraph | Alto | Parches pequeños, upstream pin, CI, registro de divergencias |
| API y dominio CodeGraph variables | Alto | Contrato lógico, evitar IDs numéricos públicos |
| Licencias mixtas Zed/CodeGraph/GPUI | Alto | Auditoría por crate/archivo antes de publicar |
| RocksDB vs SQLite D20 no resuelto | Medio | No construir aún migraciones; primer vertical slice sobre CodeGraph existente |
| Grafo mutable inconsistente | Alto | Snapshot candidato y publicación atómica |
| UI grandes grafos | Alto | Culling, agregación, paginación, benchmark |
| Código sin guardar desincronizado | Alto | Overlay versionado + revisión obligatoria en respuesta |
| LSP duplicado | Medio | proveedor Zed / standalone con selección según capacidades |
| Agente externo ejecuta fuera de permisos Zed | Alto | políticas en proceso agente, sesiones supervisadas, confianza de workspace |
| CodeGraph Pro no disponible | Medio | construir análisis V2 comunitario/propio y marcar cobertura parcial |
| Engram y CodeGraph duplican memoria | Medio | mantener una sola memoria efectiva y uso contextual de MCP |
| Producto enorme para una persona | Alto | roadmap por slices, evitar sobreingeniería y promesas prematuras |

## Preguntas pendientes

1. D20: RocksDB+SQLite o migración completa. Recomendación: RocksDB para grafo, SQLite solo para preferencias.
2. D21: proyección canónica a demanda vs copia persistida: preferir a demanda hasta benchmark.
3. ¿Cómo enlazar el proceso engine con las APIs de transporte y lifecycle del fork exacto de Zed?
4. ¿Qué versión y contrato RPC de Gentle Shell se fijarán? Usar su upstream y crate `pi-rpc`, comprobar comandos.
5. ¿Qué semántica exacta de IDs conserva posición ante renames/moves con múltiples símbolos de igual nombre?
6. ¿Qué layouts y dependencia Rust cumplen performance/licencias, tras pruebas comparativas?
7. ¿Cómo se distribuyen binarios en Windows/macOS/Linux y qué licencias aplica cada distribución?
