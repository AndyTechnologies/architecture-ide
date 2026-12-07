# El motor y su consumidor: la frontera del producto

Este documento fija la frontera entre el motor y lo que lo muestra. ADR-001
(`docs/bible/decisions/ADR-001-product-boundary.md`) decide que el producto no es un editor de
código; lo que se decide acá es qué parte del producto es reemplazable y qué parte no.

Una frase antes de seguir, para que no se lea ninguna otra como una degradación: **el producto es el
motor; la interfaz es un consumidor entre varios posibles.** La aplicación de escritorio es el
cliente actual. Que el frontend sea reemplazable no lo saca de la ecuación ni lo convierte en un
accesorio.

## 1. El producto es el motor

El repositorio existe para producir extracción, IR canónico, identidad, snapshots y resolución. Eso
es lo que no se compra hecho, lo que tiene contrato propio y lo que sostiene la tesis del proyecto:
la arquitectura se descubre desde la evidencia del código, no se adivina. Hoy existen la extracción
—descubrimiento, hashing, ignore—, las identidades y los snapshots; el IR canónico y la resolución
están diseñados en `docs/rfc/RFC-002-canonical-ir.md` y todavía no están construidos (`README.md`,
«Estado actual»).

El motor son los crates de `crates/`: `architecture-domain` (modelos canónicos), `architecture-ir`
(identidades y, en diseño, el IR canónico), `architecture-models` (DTOs que cruzan fronteras),
`architecture-application` (casos de uso y puertos), `architecture-infrastructure` (adaptadores) y
`architecture-transport-grpc` (la superficie de negocio). El workspace y sus direcciones de
dependencia están en `Cargo.toml` y en la tabla de `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3.
`apps/desktop` es el armado del cliente, no el motor.

Esa superficie de negocio ya existe y corre: el servidor de `architecture-transport-grpc` sirve los
tres servicios en un listener de loopback y el host lo arranca al iniciar
(`apps/desktop/src-tauri/src/bootstrap.rs`). El cliente es lo que todavía no la usa.

## 2. El frontend es un consumidor intercambiable

Hoy el cliente es Tauri v2 con React 19, y lo que muestra es una demo de estadísticas, no todavía una
vista de arquitectura. Mañana tiene que poder ser un fork de Zed, una extensión de Zed, una extensión
de VS Code o algo que todavía no existe, sin tocar el motor ni su contrato.

Eso no es una intención: hay dos hechos verificados que lo sostienen.

- **La capa de aplicación y el dominio no pueden depender de Tauri.** La tabla de crates de ADR-031
  prohíbe `tauri` en `architecture-domain`, `architecture-application`,
  `architecture-infrastructure` y `architecture-transport-grpc`, y su decisión 3 lo resume: `tauri`
  aparece solo en `apps/desktop`. Hoy es literal: el único manifiesto que declara `tauri` es
  `apps/desktop/src-tauri/Cargo.toml`, y el gate `cargo tree -p architecture-domain -i tauri` no
  debe producir árbol: hoy termina con el error `package ID specification 'tauri' did not match any
  packages`, que es la prueba por el otro lado de que `tauri` no está en el grafo del dominio.
- **El transporte de negocio es gRPC precisamente para que la visualización pueda cambiar.** ADR-032
  decide que el IPC de Tauri queda reducido a plumbing del host durante una ventana de deprecación,
  y rechaza explícitamente la alternativa de dejarlo como único transporte, porque no puede servir
  a un segundo consumidor. Con gRPC y gRPC-Web el contrato es el mismo para cualquier cliente que
  sepa hablar protocol buffers.

Estado de hoy, para que la decisión no se lea como si ya estuviera hecha: el servidor gRPC corre en el
host y sirve `WorkspaceService`, `IndexingService` y `ConfigService` (F6/F7), el WebView todavía no lo
consume (F8 en `docs/rfc/RFC-001-refactor-grpc.md` §11), y el canal IPC del host sigue llevando 12
comandos de negocio en ventana de deprecación más la demo de estadísticas, que F9 retira con su gate
estático.

## 3. Qué implica para el contrato

El contrato tiene que ser neutral respecto del frontend. Las consecuencias concretas:

- **Una operación que existe solo porque una interfaz la necesita no pertenece al contrato central
  sin una razón declarada.** El caso ya resuelto en el repositorio es `calculate_statistics`: es
  andamiaje de la demo, se queda como comando de Tauri y no entra en la superficie gRPC, porque
  migrarlo sería convertir un demo en una obligación de compatibilidad (`proto/README.md`, "Why
  there is no statistics RPC").
- **El layout y la posición de los nodos son estado del renderer, y el contrato todavía no dice
  quién los posee.** ABIERTO. `proto/architecture/v1/` no tiene ningún mensaje de layout,
  `graph.proto` no existe y `GraphService` está diferido. ADR-007 define una proyección y un layout
  determinista que produce DTOs neutrales respecto del renderer, y deja el estado específico del
  renderer en el adaptador del frontend; nada de eso está en el contrato, así que la propiedad de
  las posiciones no está decidida ahí.
- **El indexado a nivel de buffer —contenido de editor sin guardar— es una capacidad con forma de
  editor que este contrato no tiene, y que un consumidor editor requeriría.** ABIERTO. Hoy
  `OpenWorkspaceRequest` es una ruta del sistema de archivos y el indexado procesa los bytes que lee
  del disco. Ningún mensaje acepta contenido que todavía no está en un archivo. Si un consumidor
  editor necesita hechos sobre buffers sin guardar, el contrato actual no se los puede dar, y por
  dónde entraría esa capacidad no está decidido acá.

Las dos preguntas abiertas se marcan como abiertas a propósito: este documento fija la frontera y
no la resuelve. Resolverlas es una propuesta en `docs/rfc/`, no una consecuencia de este texto. La
propuesta que hoy las trata es `docs/rfc/RFC-006-consumer-agnostic-contract.md` —§7 para las fuentes
que no son archivos y §6 para la taxonomía de errores—, en estado `Proposed`: describe el hueco y no
lo resuelve, y no autoriza ningún cambio de `.proto` (su §1).

## 4. Lo que esto NO significa

No significa que el frontend no importe ni que se deje de mantener. Significa que es reemplazable, y
que reemplazarlo no puede ser una reescritura del motor: el día que cambiar de cliente obligue a
tocar el dominio, la aplicación o el contrato, la frontera falló.

Tampoco es permiso para construir una interfaz mala. Que el consumidor sea intercambiable no vuelve
irrelevante al consumidor de hoy, que es el que se usa.
