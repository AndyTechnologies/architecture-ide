# architecture-ide

> **El problema no es cuánto código produces. Es cuánto entiendes de él.**

**Índice**

- [architecture-ide](#architecture-ide)
- [P - PROBLEM](#p---problem)
- [A - AGITATION](#a---agitation)
- [S - SOLUTION](#s---solution)
  - [1. Análisis estático sobre AST y CST, no adivinación](#1-análisis-estático-sobre-ast-y-cst-no-adivinación)
  - [2. Determinismo, no probabilidades](#2-determinismo-no-probabilidades)
  - [3. Sin LLMs y sin APIs externas: motor local](#3-sin-llms-y-sin-apis-externas-motor-local)
  - [4. Arquitectura, no solo archivos: el Architecture Graph](#4-arquitectura-no-solo-archivos-el-architecture-graph)
  - [5. Evidencia antes que inferencia: la ambigüedad se reporta como ambigüedad](#5-evidencia-antes-que-inferencia-la-ambigüedad-se-reporta-como-ambigüedad)
- [Arquitectura y frontera del producto](#arquitectura-y-frontera-del-producto)
- [Estado actual](#estado-actual)
- [¿Por qué ahora?](#por-qué-ahora)
- [Código abierto. Sin barreras. Sin suscripciones.](#código-abierto-sin-barreras-sin-suscripciones)
- [Explora el repositorio](#explora-el-repositorio)
- [Mensaje central y lemas](#mensaje-central-y-lemas)
- [Stack](#stack)
- [Workspace de seis crates](#workspace-de-seis-crates)
- [Requisitos](#requisitos)
- [Cómo ejecutarlo](#cómo-ejecutarlo)
- [Cómo verificar el estado](#cómo-verificar-el-estado)
- [Estructura del repositorio](#estructura-del-repositorio)
- [Documentación](#documentación)
- [Estado del proyecto](#estado-del-proyecto)
- [Contribuir](#contribuir)
- [Licencia](#licencia)

---

## P - PROBLEM

La IA hizo que escribir código sea más fácil que nunca. Entenderlo no se volvió más fácil.

Hoy se puede generar un módulo, un servicio o una migración completa en minutos. Lo difícil quedó en otro lugar: saber qué se construyó, cómo encaja con lo que ya existía y qué parte del sistema acaba de cambiar.

La pregunta incómoda no es cuánto código producís. Es esta: ¿conocés realmente la arquitectura de lo que acabás de construir?

Los editores te dejan navegar archivos. Las herramientas de IA te explican fragmentos, un archivo por vez, con la confianza de un texto generado. Ninguna de las dos responde por la estructura completa. Se necesita algo distinto.

---

## A - AGITATION

Generar código sin entender su arquitectura es construir edificios cada vez más grandes sin revisar los planos. El edificio se levanta igual. El problema aparece después, cuando hay que cambiarlo.

La automatización acelera justamente eso. Cuánto más rápido se produce, menos tiempo queda para revisar qué se produjo. La deuda estructural deja de ser una metáfora: aparece como dependencias que nadie declaró, ciclos que nadie vio y límites que se cruzaron sin que nadie lo notara.

Una explicación plausible no es evidencia. Un modelo que describe tu arquitectura sin poder mostrar de dónde sale cada afirmación está adivinando con buena redacción. Delegar la comprensión a otro modelo no resuelve el problema: lo mueve de lugar.

El futuro no es generar más código más rápido. Es mantener el control de todo ese código.

---

## S - SOLUTION

architecture-ide nace como un IDE centrado en analizar, descubrir y visualizar la arquitectura del software desde su propio código fuente.

La idea fundacional es una sola: la arquitectura se descubre desde la evidencia, nunca se inventa por predicción.

Cinco pilares sostienen esa idea.

### 1. Análisis estático sobre AST y CST, no adivinación

El análisis se apoya en los árboles de sintaxis que produce el propio código (AST y CST), no en heurísticas sobre texto ni en patrones de nombres. Una relación existe porque el código la expresa, no porque parezca probable.

### 2. Determinismo, no probabilidades

Las mismas entradas deben producir los mismos resultados. Hoy esa regla ya se cumple en las identidades: snapshot, nodo, arista y warning son digests de 32 bytes derivados del contenido, y el mismo input produce el mismo id. Un análisis que cambia entre ejecuciones no sirve como evidencia.

### 3. Sin LLMs y sin APIs externas: motor local

El motor corre en la máquina, en Rust, sin enviar el código a ningún servicio y sin consultar un modelo para decidir qué es una dependencia. La comprensión no se delega: se calcula.

### 4. Arquitectura, no solo archivos: el Architecture Graph

El objetivo no es otro árbol de archivos. Es un Architecture Graph: nodos y aristas tipados, con procedencia, que se pueda proyectar en vistas físicas y lógicas, por nivel de proyecto y de módulo. El árbol de archivos es la entrada, no el resultado.

### 5. Evidencia antes que inferencia: la ambigüedad se reporta como ambigüedad

Toda relación debe poder rastrearse a una ubicación en el archivo y al adaptador que la produjo. Lo que no se puede resolver no se convierte en una arista inventada: se reporta como `unresolved`, `ambiguous` o `unsupported`, y queda visible como warning.

---

## Arquitectura y frontera del producto

**El producto es el motor; la interfaz es un consumidor entre varios posibles.** El motor son los
seis crates de `crates/`; `apps/desktop` es el armado del cliente de hoy (Tauri v2 + React 19) y no es
el producto. Qué es reemplazable y qué no lo fija `docs/PRODUCT_BOUNDARY.md`.

- **El centro es el dominio puro.** `architecture-domain` no depende de ningún otro crate del
  workspace y su única dependencia normal es `serde`; el tiempo entra como `Timestamp` y los
  metadatos son `MetadataMap` sobre `BTreeMap`. Se comprueba con
  `cargo tree -p architecture-domain --depth 1 -e normal`.
- **Las identidades se derivan del contenido, no se asignan.** `architecture-ir` produce con BLAKE3
  los digests de snapshot, nodo, arista y warning (`crates/architecture-ir/src/identity.rs`); el
  dominio no depende de él.
- **El transporte de negocio es gRPC sobre Protocol Buffers.** `proto/architecture/v1/` es la única
  fuente del contrato y el servidor de `architecture-transport-grpc` corre en el host, sirviendo gRPC
  nativo y gRPC-Web en un solo listener. El IPC de Tauri todavía lleva doce comandos de negocio en
  ventana de deprecación: ADR-032 los reduce a plumbing del host y F9 los retira.
- **Los bordes se verifican, no se suponen.** El grafo objetivo de crates y los comandos que lo
  comprueban están en `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3/§4; `AGENTS.md` §3 y §6 los repiten para
  trabajar.

Los documentos que poseen cada tema, que este README no duplica:

| Tema | Documento que lo posee |
| --- | --- |
| El contrato de negocio y su generación | `proto/architecture/v1/*.proto` y `proto/README.md` |
| Transporte, capas y grafo de crates | `docs/rfc/RFC-001-refactor-grpc.md` y `docs/rfc/f0.2/` |
| IR canónico, identidad y procedencia | `docs/rfc/RFC-002-canonical-ir.md` |
| Qué documento decide qué área de la serie | `docs/rfc/RFC-SERIES-MAP.md` §3 |
| Decisiones y su registro | `docs/bible/DECISIONS.md` y `docs/bible/decisions/` |
| La frontera motor/consumidor | `docs/PRODUCT_BOUNDARY.md` |
| Proceso, obligaciones y gates | `CONTRIBUTING.md` |
| Cómo trabajar acá como agente | `AGENTS.md` |

RFC-001 está `Accepted` desde el 2026-12-07 para F1–F7 y no autoriza F8–F12; RFC-002 y RFC-006
están en estado `Proposed`: mandan sobre el diseño y no autorizan implementar (`AGENTS.md` §2).

---

## Estado actual

Cada capacidad dice en qué estado está, y los tres estados no se mezclan. **Implementado** existe en
el árbol y tiene test; **En progreso** está empezado y se ve dónde; **Planificado** está propuesto o
diseñado en un documento y todavía no tiene código. Un lector tiene que poder distinguir lo aprobado
y construido de lo propuesto y no construido.

**Implementado** — existe hoy, verificado en el árbol:

- El workspace como seis crates más el host, con bordes de compilación verificables por `cargo tree`
  (`Cargo.toml`; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3).
- El modelo canónico del dominio: identificadores opacos, seis `EdgeKind` —`Calls`, `Implements` y
  `Extends` marcadas como futuras—, `Viewpoint` `Physical`/`Logical`, cuatro `AbstractionLevel`
  (`Orchestration`, `Project`, `Module`, `Symbol`), cinco estados de resolución con evidencia,
  `Timestamp` y `MetadataMap` (`crates/architecture-domain/src/`).
- Identidades BLAKE3 derivadas del contenido —snapshot, nodo, arista y warning— en `architecture-ir`,
  fuera de la capa que las usa (`crates/architecture-ir/src/identity.rs`).
- Descubrimiento de workspace —Cargo, npm, pnpm y `tsconfig`, proyectos anidados, monorepos con globs
  de `member` sin expandir—, reglas de ignore con `.archide.ignore` generado que no se sobrescribe, y
  recorrido y hashing BLAKE3 en paralelo sobre un pool de Rayon compartido, con 11 árboles de
  fixtures (`crates/architecture-infrastructure/src/`, `tests/fixtures/`).
- El contrato del grafo —`ArchitectureGraphRepository`, un value object y ningún trait del grafo—
  con una suite de contrato reutilizable y dos backends intercambiables, Legacy y Petgraph sobre
  `StableGraph`, más la prueba de equivalencia entre ambos
  (`crates/architecture-infrastructure/src/graph/`,
  `crates/architecture-infrastructure/tests/petgraph_equivalence.rs`).
- El contrato de negocio en cuatro `.proto`: 11 RPC en tres servicios. El Rust se genera en el build y
  el TypeScript se commitea (`proto/architecture/v1/`,
  `crates/architecture-transport-grpc/build.rs`, `src/lib/grpc/generated/`).
- El servidor gRPC reutilizable con su modelo de seguridad —loopback, puerto efímero, token bearer de
  32 bytes, `Host` y `Origin` explícitos, CORS, tope de mensaje decodificado, timeout, errores
  sanitizados, shutdown que invalida el token y libera el puerto— y gRPC nativo más gRPC-Web en un
  solo listener (`crates/architecture-transport-grpc/src/server/` y `src/middleware/`).
- El bus de eventos de sesión: secuencias desde 1 sin huecos, replay acotado, resync cuando un
  observador se atrasa, terminal retenido y desconexión que no cancela el indexado
  (`crates/architecture-application/src/session_event.rs`,
  `crates/architecture-infrastructure/src/session_bus.rs`).
- Los tres servicios sobre ese servidor: `WorkspaceService` con 3 RPC unarios, `IndexingService` con 5
  unarios y `WatchIndexingSession` en server streaming real, y `ConfigService` con 2 RPC sobre los dos
  scopes (`crates/architecture-transport-grpc/src/services/`).
- El host arranca el servidor, publica endpoint y credencial en su propio WebView detrás de dos
  guardas, impone la política de navegación y drena el servidor al salir
  (`apps/desktop/src-tauri/src/bootstrap.rs`, `.../composition.rs`).
- El store de configuración con los dos scopes —por usuario y por proyecto— detrás de dos puertos, con
  el valor por usuario en el dominio (`crates/architecture-domain/src/workspace/mod.rs`,
  `crates/architecture-infrastructure/src/config.rs`, `crates/architecture-application/src/ports.rs`).

**En progreso** — empezado, y se ve dónde:

- `architecture-application::graph_service` es un stub: las proyecciones y el grafo completo devuelven
  `InvalidState("not implemented yet")` y `get_warnings` una colección vacía
  (`crates/architecture-application/src/application.rs:199@sha256:3c8881be5acb2462`). Por eso `GraphService` todavía no está
  en el contrato (`proto/README.md`, "Why `graph.proto` is absent").
- La arista `architecture-transport-grpc → architecture-models` está declarada y todavía sin
  consumidor, registrada como tal en el log (L32, punto (d)). Nota del 2026-12-10: este punto ya no
  está en progreso. La arista salió del manifiesto el 2026-12-09 en la issue #40, Q1 (PR #49), en vez
  de darle un consumidor inventado: la conversión va de protobuf al dominio sin pasar por los DTOs, y
  `crates/architecture-transport-grpc/Cargo.toml` lo registra en un comentario sobre esa línea. El
  punto se conserva tal cual porque este repositorio no reescribe el pasado.
- Nada más está a medio construir de forma verificable.

**Planificado** — propuesto o diseñado en un documento, sin código:

- El cliente frontend sobre gRPC-Web (RFC-001 F8): hoy la interfaz consume un solo comando IPC, el de
  la demo (`src/lib/tauri/commands.ts`).
- Retirar el IPC de negocio del host (RFC-001 F9): hoy el host registra 13 comandos —12 de negocio y
  la demo— y el gate estático de F9 todavía no existe (`apps/desktop/src-tauri/src/lib.rs`).
- Reconciliar los documentos que no reflejan el código (F10): la lista con evidencia está en
  `AGENTS.md` §5.
- Endurecimiento (F11) y verificación final (F12).
- El IR canónico de RFC-002, y los frontends de lenguaje, el análisis, las proyecciones y la vista de
  grafo de RFC-003 a RFC-005, que todavía no tienen documento (`docs/rfc/RFC-SERIES-MAP.md` §3).
- Cómputo incremental y persistencia (`docs/bible/ROADMAP.md`, Phase 7).
- Lo que cubre RFC-006, que está `Proposed` y no aprobado: superficie publicada del grafo, consultas de
  símbolo y posición, versiones de analizador y configuración, la decisión de admisión por archivo con
  su motivo de omisión, el diff de grafo, el sobre uniforme de operación con identificador de pedido y
  revisión derivada del contenido, la taxonomía de errores y las fuentes que no son archivos.

Los conteos de test no se escriben acá porque cambian con cada slice; los comandos y los resultados
observados están en el `## Log` de `odd/tasks/refactor-grpc-and-layering.md`.

---

## ¿Por qué ahora?

Cuánto más capaces son las herramientas que generan software, más importantes son las herramientas que nos dejan entenderlo. No es una carrera contra la IA. Es construir lo que hace falta para trabajar con ella sin perder el control.

Escribir código dejó de ser el cuello de botella. Entender qué se escribió es el trabajo que queda, y hoy casi nadie lo tiene resuelto.

---

## Código abierto. Sin barreras. Sin suscripciones.

architecture-ide es open source bajo licencia MIT. Se puede usar, leer, modificar y redistribuir sin planes, cuotas ni funciones bloqueadas. El texto completo de la licencia está en [LICENSE](LICENSE).

---

## Explora el repositorio

El código, los tests, los RFC y los ADRs están en GitHub:

[github.com/AndyTechnologies/architecture-ide](https://github.com/AndyTechnologies/architecture-ide)

Si el problema te resulta familiar, el repositorio es el mejor lugar para discutirlo. Abrí un issue con un caso concreto: un workspace, una dependencia inesperada, una explicación que no se puede verificar.

---

## Mensaje central y lemas

> **AI generates code. Who understands the architecture?**
>
> La IA genera código. ¿Quién entiende su arquitectura?

Alternativas:

- **Stop reading files. Start understanding architecture.**
- **Understand the architecture behind every line of code.**
- **Less guessing. More evidence. Deterministic architecture analysis.**
- **Your code has a structure. It is time to see it.**

---

## Stack

| Capa | Tecnología | Versión |
|---|---|---|
| Backend | Rust | 1.98.0 (edition 2024, fijado en `rust-toolchain.toml`) |
| Transporte de negocio | gRPC y gRPC-Web: `tonic`, `tonic-web`, `prost` | 0.14.9 / 0.14.6 |
| Contrato | Protocol Buffers y `protoc` | `libprotoc 36.1`, externo al workspace |
| Shell de escritorio | Tauri | 2 |
| IPC heredado del host | Tauri IPC | 2 (en deprecación, ADR-032) |
| Frontend | React | 19.1 |
| Lenguaje frontend | TypeScript | ~6.0 (strict) |
| Build frontend | Vite | 8.0 |
| Testing frontend | Vitest + Testing Library | 5.1 |
| Linting | ESLint (flat config), clippy | — |
| Formatter Rust | rustfmt | — |
| Gestor de paquetes | bun | 1.4+ |

---

## Workspace de seis crates

El workspace de Cargo está en la raíz (`Cargo.toml`, `resolver = "3"`) y contiene seis crates de producción en `crates/` más el host de escritorio en `apps/desktop/src-tauri`: `members = ["crates/*", "apps/desktop/src-tauri"]`.

| Crate | Responsabilidad | Puede depender de |
|---|---|---|
| `architecture-domain` | Modelos canónicos: identificadores opacos, nodos, aristas, grafo como value object, snapshot, warnings y contratos de dominio. | Ningún crate del workspace. Terceros: solo `serde` es dependencia normal; `serde_json` queda como `dev-dependency` para los tests. |
| `architecture-ir` | Derivación de identidades canónicas (BLAKE3) a partir de entradas de primitivas. | Ningún crate del workspace. Terceros: `serde`, `blake3`, `hex`, `thiserror`. |
| `architecture-models` | DTOs y representaciones de serialización que cruzan fronteras. | `architecture-domain`; `architecture-ir` solo como `dev-dependency` (un test de DTO deriva una identidad de warning). |
| `architecture-application` | Casos de uso y puertos técnicos; orquesta valores del dominio sin adaptadores concretos. | `architecture-domain`. Declara sus puertos (`SessionCoordinator`, `WorkspaceDiscovery`, `ProjectConfigStore` y `GlobalConfigStore`) y los adaptadores concretos viven en el composition root del host (`apps/desktop/src-tauri/src/composition.rs`). Nota del 2026-12-10: esta celda decía «`architecture-domain`, `architecture-models`»; la arista a `architecture-models` salió del manifiesto en F4 (2026-12-07) y la issue #41 (PR #46) corrigió la misma afirmación en la cabecera del crate. |
| `architecture-infrastructure` | Adaptadores concretos: filesystem, ignore, hashing, config, manifiestos, walker y coordinación de indexado. | `architecture-domain`, `architecture-ir`, `architecture-application`; `architecture-models` está deliberadamente ausente porque ningún módulo nombra un DTO. |
| `architecture-transport-grpc` | Servidor gRPC reutilizable, los tres servicios, middleware de seguridad y mapeo de errores a status. | `architecture-application` y `architecture-domain` (por la enmienda F6a: la superficie pública de `application` está tipada con el dominio). Nunca `architecture-infrastructure` ni `tauri`. Nota del 2026-12-10: esta celda decía «`architecture-application`, `architecture-models` y `architecture-domain`»; la arista a `architecture-models` salió del manifiesto el 2026-12-09 en la issue #40, Q1 (PR #49), sin consumidor de código en el crate, y `crates/architecture-transport-grpc/Cargo.toml` lo registra en un comentario sobre esa línea. La enmienda F6a no se toca: sigue en pie y es la que justifica `architecture-domain`. La nota cuatro líneas abajo ya registraba el retiro; esta celda era la que la contradecía. |

Dirección de dependencias: `domain` no depende de ningún crate del workspace, y `ir` tampoco; `models` depende de `domain` y, solo para compilar sus tests, de `ir`; `infrastructure` de `domain`, `ir` y `application`; `application` de `domain` y `models`; `transport-grpc` de `application`, `models` y `domain` —esta última por la enmienda F6a, registrada en `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 y en el log L32—, y nunca de `infrastructure` ni de `tauri`. Ninguna capa central depende de Tauri: el host (`apps/desktop/src-tauri`) es el único lugar donde `tauri` puede aparecer y el único que puede depender de cualquiera de los seis crates.

Nota del 2026-12-10: el párrafo anterior nombra dos aristas que los manifiestos ya no declaran. La de `application` hacia `models` salió del manifiesto de `architecture-application` en F4 (2026-12-07) y la afirmación se corrigió en la issue #41 (PR #46); la de `transport-grpc` hacia `models` salió el 2026-12-09 en la issue #40, Q1 (PR #49), y `crates/architecture-transport-grpc/Cargo.toml` lo registra en un comentario sobre esa línea. La enmienda F6a no se toca: sigue en pie, lo que cambió es que una de las aristas junto a las que se leía ya no existe. La autoridad son los manifiestos: `architecture-application` declara `architecture-domain` solamente, y `architecture-transport-grpc` declara `architecture-application` y `architecture-domain`. El párrafo se conserva tal cual porque este repositorio no reescribe el pasado.

Estado de la migración: los seis crates contienen código y el host declara dependencia directa de cinco de ellos —`architecture-domain`, `architecture-models`, `architecture-application`, `architecture-infrastructure` y `architecture-transport-grpc`—. `architecture-ir` no es dependencia directa del host: solo se alcanza de forma transitiva, porque lo declaran `architecture-infrastructure` como dependencia normal y `architecture-models` como `dev-dependency`. El host en `apps/desktop/src-tauri/src/` contiene el arranque de Tauri, el composition root, el bootstrap del servidor, el registro de los 13 comandos IPC —12 de negocio en ventana de deprecación más la demo de estadísticas—, la demo (`core`) y el DTO heredado (`legacy_statistics`).

---

## Requisitos

- **Rust 1.98.0**, el canal fijado en `rust-toolchain.toml`, con los componentes `rustfmt` y `clippy`.
- **Node.js ≥ 20** o **bun ≥ 1.4**. El lockfile del frontend es `bun.lock`.
- **protoc** (`libprotoc 36.1` en el árbol medido). Lo necesita el build de `architecture-transport-grpc` para generar el Rust desde `proto/`; no se vendoriza. El TypeScript commiteado no lo necesita para compilar.
- **Linux**: `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `libayatana-appindicator3`, `librsvg2`, `gcc` y `pkg-config`.
- **macOS**: Xcode Command Line Tools.
- **Windows**: MSVC y WebView2 Runtime.

---

## Cómo ejecutarlo

Scripts definidos en `package.json`:

| Script | Descripción |
|---|---|
| `bun run dev` | Vite dev server solo, sin Rust |
| `bun run build` | TypeScript + Vite build de producción |
| `bun run preview` | Preview de `dist/` |
| `bun run proto:gen` | Regenera `src/lib/grpc/generated/` desde `proto/` (necesita `protoc` y `bun install` hecho) |
| `bun run tauri:dev` | App de escritorio completa: `tauri dev --config apps/desktop/src-tauri/tauri.conf.json` |
| `bun run tauri:build` | Build de producción y bundle: `tauri build --config apps/desktop/src-tauri/tauri.conf.json` |
| `bun run tauri` | Passthrough al CLI de Tauri, sin `--config`: hay que pasarle sus propios argumentos, porque `--config` es una opción de cada subcomando |
| `bun run lint` | ESLint (flat config) |
| `bun run typecheck` | `tsc --noEmit` |
| `bun run test` | Vitest run |
| `bun run test:watch` | Vitest en watch mode |

Comandos de la aplicación y del workspace:

```bash
bun install                      # dependencias del frontend
bun run dev                      # frontend solo (Vite), sin Rust
bun run tauri:dev                # app completa (requiere display gráfico)
bun run tauri:build              # build de producción y bundle de instaladores
bun run proto:gen                # regenera el TypeScript del contrato desde proto/

cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Los gates y su orden son los de `CONTRIBUTING.md` §6; acá están solo los comandos.

Los scripts `tauri:dev` y `tauri:build` se ejecutan desde la raíz del repositorio: la ruta de configuración `apps/desktop/src-tauri/tauri.conf.json` se resuelve desde el directorio de invocación, y el script `tauri` a secas no la lleva. `bun run tauri:dev` requiere display gráfico; en una máquina sin uno sirve un display virtual como `xvfb-run`.

---

## Cómo verificar el estado

Este README no fija una lista de gates propia, porque una segunda lista se desincroniza de la
primera. Los gates son los de `CONTRIBUTING.md` §6 —Rust, frontend y la reproducibilidad del
contrato generado— y los del grafo de crates son los de `AGENTS.md` §6. Desde la raíz:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
bun run test && bun run typecheck && bun run lint

cargo tree -p architecture-domain --depth 1 -e normal       # serde y nada más
cargo tree -p architecture-application --depth 1 -e normal  # sin architecture-infrastructure
cargo build -p architecture-transport-grpc                  # genera el Rust desde proto/ (necesita protoc)
bun run proto:gen                                           # segunda corrida: git diff --exit-code -- src/lib/grpc/generated limpio
```

La corrida de workspace tarda: el host enlaza Tauri. Por eso `AGENTS.md` §3.7 pide `-p <crate>`
mientras se itera y deja el gate completo a quien integra.

---

## Estructura del repositorio

```text
architecture-ide/
├── apps/
│   └── desktop/
│       └── src-tauri/   # host Tauri: arranque, composition root, bootstrap del servidor,
│                        #   comandos IPC heredados y DTO heredado
├── crates/          # seis crates del workspace: domain, ir, models, application,
│                    # infrastructure y transport-grpc
├── proto/           # el contrato: cuatro .proto en architecture/v1 y las reglas de proto/README.md
├── src/             # frontend React 19 + TypeScript: la demo de estadísticas y el
│                    #   TypeScript generado en src/lib/grpc/generated/
├── docs/            # rfc/ (RFC-001, RFC-002, RFC-006 y f0.2/), bible/ y los estudios sin autoridad
├── odd/             # documentos de tarea y el log de cada avance
├── tests/fixtures/  # 11 árboles de fixtures de descubrimiento
├── Cargo.toml       # workspace: crates/* y apps/desktop/src-tauri
├── rust-toolchain.toml
└── package.json
```

---

## Documentación

Cada tema tiene un dueño; el índice de arriba dice cuál. Los documentos que un lector de este README
va a querer abrir:

- [`docs/HOW-IT-WORKS.md`](docs/HOW-IT-WORKS.md) — **empezá por acá**: el flujo completo explicado desde cero, con diagramas. Qué hace el producto, cómo indexa, cómo deriva la identidad y cómo sale del motor.
- [`proto/README.md`](proto/README.md) — el contrato de negocio: servicios y RPC, reglas de los `.proto` y por qué `graph.proto` no existe.
- [`docs/rfc/RFC-001-refactor-grpc.md`](docs/rfc/RFC-001-refactor-grpc.md) — refactor a capas y transporte gRPC, con las fases F1..F12. Estado: Accepted para F1..F7 (2026-12-07); F8..F12 no autorizadas.
- [`docs/rfc/RFC-002-canonical-ir.md`](docs/rfc/RFC-002-canonical-ir.md) — IR canónico, identidad y procedencia. Estado: Proposed.
- [`docs/rfc/RFC-006-consumer-agnostic-contract.md`](docs/rfc/RFC-006-consumer-agnostic-contract.md) — qué tendría que decir el contrato para un consumidor que no es esta app. Estado: Proposed.
- [`docs/rfc/RFC-SERIES-MAP.md`](docs/rfc/RFC-SERIES-MAP.md) — mapa de la serie, dependencias y propiedad de cada área.
- [`docs/rfc/f0.2/`](docs/rfc/f0.2/) — grafo de crates, seguridad del servidor local, gRPC-Web, streaming, bootstrap del host y evaluación de Petgraph.
- [`docs/PRODUCT_BOUNDARY.md`](docs/PRODUCT_BOUNDARY.md) — la frontera motor/consumidor y sus preguntas abiertas.
- [`docs/bible/DECISIONS.md`](docs/bible/DECISIONS.md) y [`docs/bible/decisions/`](docs/bible/decisions/) — el registro de decisiones y sus archivos, ADR-030 a ADR-034 incluidos.
- [`docs/bible/ROADMAP.md`](docs/bible/ROADMAP.md) — fases de producto y definición de release; no manda sobre el contrato ni sobre la arquitectura.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — las siete obligaciones, los gates y dónde vive la autoridad.
- [`AGENTS.md`](AGENTS.md) — el mapa para un agente: orden de autoridad, reglas duras y documentos desfasados.
- [`odd/tasks/refactor-grpc-and-layering.md`](odd/tasks/refactor-grpc-and-layering.md) — el log del refactor: comandos exactos y resultados medidos de F0.2 a F7.
- [`docs/ENGRAM.md`](docs/ENGRAM.md) — memoria del proyecto con Engram: workflow, regla de sincronización, checklist de PR y privacidad.

Sin autoridad, aunque se lean: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) describe el layout
previo al split en crates, y [`docs/bible/PROJECT_BIBLE.md`](docs/bible/PROJECT_BIBLE.md) y
[`docs/codegraph-vendored-subset.md`](docs/codegraph-vendored-subset.md) son referencia, no decisión
(`AGENTS.md` §2 y §5).

---

## Estado del proyecto

El split en capas está hecho y el transporte está en el árbol: seis crates, un solo lockfile en la raíz
y el host Tauri en `apps/desktop/src-tauri`, el único lugar donde aparece `tauri`. El host declara
cinco crates del workspace y arranca el servidor gRPC al iniciar. `architecture-domain` compila con
`serde` como única dependencia normal y no tiene reloj; las identidades viven en `architecture-ir`.
La app se verificó arrancando bajo display virtual: el servidor quedó escuchando en loopback con
puerto efímero, la ventana abrió y el cierre drenó el servidor (log L36). La CSP es restrictiva —su
`connect-src` nombra `http://127.0.0.1:*` por el servidor local—, la capability es `core:default` y
el indexado no ejecuta código del proyecto. No hay release ni versión estable. Lo que falta está en
la tabla de estado de arriba, no en este párrafo.

---

## Contribuir

Antes de contribuir, leé [`CONTRIBUTING.md`](CONTRIBUTING.md): están las obligaciones del repositorio y la razón de cada una.

Abrí un issue o un pull request con un caso concreto y su evidencia: un workspace, una entrada, el resultado observado y el esperado. De los RFC publicados, RFC-001 está aceptado para F1–F7 y no autoriza el resto de sus fases, mientras RFC-002 y RFC-006 siguen en estado `Proposed` y no autorizan implementar, así que una crítica al diseño que nombre el documento y la sección es más útil que una opinión general. No hay CLA ni gobernanza formal: la revisión es técnica y se apoya en los tests. Si cambiás comportamiento, agregá el test que lo cubre y actualizá la documentación que lo describe. La memoria del proyecto se sincroniza con Engram antes de abrir un pull request, y el store (`.engram/`) no se versiona: un pull request sin el sync al día llega a revisión sin el contexto en el que se tomó la decisión. El workflow exacto, el checklist de PR y las reglas de privacidad están en [`docs/ENGRAM.md`](docs/ENGRAM.md).
---

## Licencia

MIT. La licencia está declarada como `MIT` en `[workspace.package]` de `Cargo.toml` y en `package.json`; el texto completo está en [LICENSE](LICENSE).

---

architecture-ide — Understand what you build.
