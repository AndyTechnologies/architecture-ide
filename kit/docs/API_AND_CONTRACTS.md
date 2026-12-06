# Contratos gRPC, API interna y compatibilidad

## Protobuf

Borrador en `contracts/proto/architecture/v1/architecture.proto`. Contrato `architecture.v1`. No requiere que Zed conozca RocksDB ni IDs internos de CodeGraph. Diseñar límites compatibles con C++, Rust y otros clientes, pero evitar prometer otros SDKs en V1.

## RPCs previstas

- `OpenWorkspace`, `CloseWorkspace`: sesión y capacidades.
- `IndexBuffer`: contenido completo de overlay versionado (el motor NO guarda el archivo).
- `FindSymbols`: búsqueda filtrada por workspace, lenguaje y texto.
- `GetProjection`: vista tipada (Project/Module/Class/Calls), paginación/límites.
- `GetLayout`: posiciones y rutas para la versión exacta de proyección, incluyendo dimensiones.
- `WatchGraph`: deltas por revisión; resync ante salto.
- `SaveNodePositions`: persistencia visual con optimismo de revisión.
- `AnalyzeImpact`: consulta de dependencias con límites y diagnóstico.

## Campos obligatorios de toda respuesta semántica

- `workspace_id`, `snapshot_id`, `revision` y estado `complete|partial|stale`.
- `source_location` y `source_version` cuando corresponda.
- Tipos explícitos de nodos/aristas y estado de resolución.
- Límites efectivos y estado de truncamiento.

## Versiones

- Versionar en paquete `architecture.v1` y mantener compatibilidad dentro de la versión cuando sea posible.
- Nunca reutilizar tags/field numbers eliminados; usar `reserved`.
- Handshake de capacidades por versión, idioma y feature (`supports_call_graph`, `supports_rename`, `supports_unsaved_buffer`, etc.).
- Si Zed recibe un resultado con `snapshot_id` no esperado, no fusionar a ciegas con otro diagrama.
- Los streams deben mantener orden de revisión y emitir invalidaciones claras.

## Autenticación y acceso

Preferir socket Unix (Linux/macOS) o alternativa equivalente segura en Windows; restricciones de filesystem/usuario y credencial local de sesión. No exponer engine en red pública. Usar timeout, cancelación y cuotas.

## Generación de bindings

Se incorporará en el fork Rust con `tonic`/`prost` si se aprueban sus dependencias. El ZIP incluye el `.proto`, pero no código generado ni servidor gRPC operativo.
