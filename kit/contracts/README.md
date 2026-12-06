# Contratos del sistema

`proto/architecture/v1/architecture.proto` es un **contrato de diseño preliminar** que se podrá modificar antes de su primera publicación estable. Incluye apertura de workspaces, overlays versionados, consultas, layouts, posiciones ancladas y watch de revisiones.

Al generar Rust bindings en el fork, versionar el `.proto` y añadir tests de compatibilidad cliente-servidor. No filtrar tipos internos `CodeGraph.NodeId` al contrato. Usar un único servicio alojado en el proceso engine (no un microservicio por RPC).
