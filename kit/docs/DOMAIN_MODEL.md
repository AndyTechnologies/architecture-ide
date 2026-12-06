# Dominio canónico — requisitos de identidad y evidencia

## Abstracción, no duplicación

CodeGraph contiene `NodeId=u64`, `EdgeId=u64` y tipos propios. Architecture IDE utilizará IDs lógicos en sus contratos. El **modelo canónico** es el significado y API estable de esos resultados, **no exige por sí solo duplicar todos los nodos en otra BD**. Una proyección derivada y versionada puede ser suficiente.

## Entidades principales

- `Workspace`: raíz, trust, opciones, revisiones de índice y buffers.
- `Project`: proyecto reconocido o inferido, con múltiples paquetes.
- `Package`: unidad reconocida por manifiesto (`Cargo.toml`, `package.json`, etc.).
- `File` / `Module`: identidad física y lógica por lenguaje.
- `Symbol`: clase, struct, interfaz, trait, función, método, campo o tipo.
- `Relation`: `Contains`, `Imports`, `Calls`, `Implements`, `Extends`, `References`, `Uses`, `Instantiates`, `RuntimeCalls` cuando exista evidencia.
- `Evidence`: ubicación de origen, versión, proveedor y estatus de resolución.
- `Snapshot`: revisión coherente y publicable, con errores explícitos.
- `Projection`: conjunto delimitado de nodos/aristas derivado de un snapshot.
- `DiagramLayout`: posiciones/rutas por vista, configuración y nodos fijados; no es evidencia de código.

## Identidad estable

El ID que viaja por gRPC **no es** el contador interno `CodeGraph.NodeId`.

- Usar clave lógica derivada de workspace, lenguaje, ruta lógica/módulo y nombre completamente calificado, o de un identificador semántico estable cuando el lenguaje lo permita.
- Normalizar rutas de forma explícita; usar rutas relativas al workspace y no rutas de usuario absolutas en la identidad persistida.
- Para sobrecargas, distinguir firmas/arity donde corresponda.
- Si un rename cambia la clave lógica, usar reconciliación guiada por Zed/LSP + equivalencia fuente y petición de usuario; nunca afirmar que dos símbolos son el mismo por parecido de nombre.
- Usar versionado y migración de estrategia de IDs; evitar acoplar claves a hashes de ubicación de línea.

## Resolución

`Resolved`: una relación sustentada y destino determinado. `Ambiguous`: varios candidatos. `Unresolved`: no se pudo determinar. `Unsupported`: el analizador no lo soporta. Solo `Resolved` se convierte en arista confirmada; el resto es diagnóstico/posibilidad identificada, no relación inventada.

## Invariantes

1. Cada arista confirmada apunta a nodos de la misma proyección/snapshot, salvo dependencia externa representada explícitamente.
2. El hash/version de cada evidencia corresponde a bytes realmente analizados.
3. Un snapshot publicado nunca contiene mutaciones incompletas.
4. Todas las consultas respetan workspace, permisos y límites de profundidad.
5. Los resultados de LSP se marcan como enriquecimiento, con versión y confianza independientes.
6. El layout no se devuelve como si fuese información semántica: posiciones son representación.

## Codificación

El crate de ejemplo `starter/architecture-core` demuestra identidades con componentes de longitud explícita, validación de relaciones y publicación de snapshots. No define aún el algoritmo final de identidad ni reemplaza los tipos de CodeGraph.
