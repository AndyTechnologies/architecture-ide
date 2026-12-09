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

## Estado actual

Nada de lo anterior se presenta como terminado. El estado real del repositorio es este:

| Estado | Qué incluye hoy |
|---|---|
| **Implementado** | Aplicación de escritorio Tauri v2 con React 19, TypeScript y Rust. Descubrimiento de workspace (Cargo, npm, pnpm y tsconfig, proyectos anidados y monorepos con `member` globs sin expandir), reglas de ignore con `.archide.ignore` generado que nunca se sobrescribe, recorrido y hashing BLAKE3 en paralelo sobre un pool de Rayon compartido, identidades derivadas del contenido y el modelo de dominio canónico: seis tipos de arista, viewpoints Physical y Logical, niveles Project y Module, y cinco estados de resolución con referencias de evidencia. Workspace de Cargo con seis crates y el split en capas completo: cinco de los seis crates ya contienen código y el host declara dependencia directa de cuatro de ellos. El dominio compila con `serde` como única dependencia normal: `serde_json` queda confinado a `dev-dependencies` para los tests, y el crate no tiene reloj ni `SystemTime` en su API pública. La suite completa de Rust y frontend está en verde, con clippy y rustfmt sin avisos. |
| **En progreso** | `architecture-ir` hoy contiene únicamente el módulo de identidad; el IR canónico está diseñado en RFC-002 y todavía no está construido. `architecture-transport-grpc` es hoy un stub con documentación. Los frontends de lenguaje, el motor del grafo y la vista del grafo todavía no existen. |
| **Visión** | Análisis sintáctico y frontends de lenguaje para Rust, TypeScript y JavaScript: ningún parser es todavía una dependencia, tree-sitter y oxc están evaluados pero no adoptados. El Architecture Graph como artefacto, con proyecciones, multi-nivel y multi-viewpoint, detección de ciclos, métricas de acoplamiento, detección de patrones de diseño y estilos arquitectónicos, y resolución semántica. Transporte gRPC y gRPC-Web: no hay directorio `proto` ni servidor en el árbol; hoy el shell de escritorio usa Tauri IPC. Cómputo incremental y persistencia en SQLite. La vista de grafo: la interfaz actual es una única demo de estadísticas. |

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
| Shell de escritorio / IPC | Tauri | 2 |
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
| `architecture-application` | Casos de uso y puertos técnicos; orquesta valores del dominio sin adaptadores concretos. | `architecture-domain`, `architecture-models`. Declara sus puertos (`SessionCoordinator`, `WorkspaceDiscovery` y `ProjectConfigStore`) y los adaptadores concretos viven en el composition root del host (`apps/desktop/src-tauri/src/composition.rs`). |
| `architecture-infrastructure` | Adaptadores concretos: filesystem, ignore, hashing, config, manifiestos, walker y coordinación de indexado. | `architecture-domain`, `architecture-ir`, `architecture-application`; `architecture-models` está deliberadamente ausente porque ningún módulo nombra un DTO. |
| `architecture-transport-grpc` | Adaptador de entrada gRPC/gRPC-Web y mapeo de errores a status. | `architecture-application`, `architecture-models` |

Dirección de dependencias: `domain` no depende de ningún crate del workspace, y `ir` tampoco; `models` depende de `domain` y, solo para compilar sus tests, de `ir`; `infrastructure` de `domain`, `ir` y `application`; `application` de `domain` y `models`; `transport-grpc` de `application` y `models`. Ninguna capa central depende de Tauri: el host (`apps/desktop/src-tauri`) es el único lugar donde `tauri` puede aparecer y el único que puede depender de todos.

Estado real de la migración: cinco de los seis crates ya contienen código, pero el host declara dependencia directa de solo cuatro: `architecture-domain`, `architecture-models`, `architecture-application` y `architecture-infrastructure`. `architecture-ir` no es dependencia directa del host y solo se alcanza de forma transitiva, porque lo declaran `architecture-infrastructure` como dependencia normal y `architecture-models` como `dev-dependency`. `architecture-transport-grpc` es hoy un stub con documentación: su `lib.rs` no contiene más que comentarios de módulo. El host en `apps/desktop/src-tauri/src/` conserva solo el arranque de Tauri, el registro de comandos IPC, la demo de estadísticas (`core`) y el DTO heredado (`legacy_statistics`).

---

## Requisitos

- **Rust 1.98.0**, el canal fijado en `rust-toolchain.toml`, con los componentes `rustfmt` y `clippy`.
- **Node.js ≥ 20** o **bun ≥ 1.4**. El lockfile del frontend es `bun.lock`.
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

cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Los scripts `tauri:dev` y `tauri:build` se ejecutan desde la raíz del repositorio: la ruta de configuración `apps/desktop/src-tauri/tauri.conf.json` se resuelve desde el directorio de invocación, y el script `tauri` a secas no la lleva. `bun run tauri:dev` requiere display gráfico; en una máquina sin uno sirve un display virtual como `xvfb-run`.

---

## Cómo verificar el estado

Los comandos que confirman las afirmaciones de este README, con el resultado esperado en el árbol actual:

```bash
bun run typecheck   # exit 0
bun run lint        # exit 0, sin problemas
bun run test        # debe terminar en verde, sin fallos

cargo test --workspace                                     # debe terminar en verde, sin fallos
cargo clippy --workspace --all-targets -- -D warnings      # exit 0, sin diagnósticos
cargo fmt --all -- --check                                 # exit 0
```

Para comprobar la dirección de dependencias del workspace:

```bash
# El dominio no debe listar ningún crate del workspace, solo terceros.
cargo tree -p architecture-domain --depth 1 -e normal

# La capa de aplicación no debe listar architecture-infrastructure.
cargo tree -p architecture-application --depth 1 -e normal
```

---

## Estructura del repositorio

```text
architecture-ide/
├── apps/
│   └── desktop/
│       └── src-tauri/   # host Tauri: arranque, comandos IPC y DTO heredado
├── crates/          # seis crates del workspace: domain, ir, models, application,
│                    # infrastructure y transport-grpc
├── src/             # frontend React 19 + TypeScript; incluye la demo de estadísticas
├── docs/            # ARCHITECTURE.md, ENGRAM.md, codegraph-vendored-subset.md,
│                    # bible/ y rfc/
├── odd/             # documentos de tarea y registro de decisiones del refactor
├── tests/fixtures/  # 11 árboles de fixtures de descubrimiento
├── Cargo.toml       # workspace: crates/* y apps/desktop/src-tauri
├── rust-toolchain.toml
└── package.json
```

---

## Documentación

- [`docs/HOW-IT-WORKS.md`](docs/HOW-IT-WORKS.md) — **empezá por acá**: el flujo completo explicado desde cero, con diagramas. Qué hace el producto, cómo indexa, cómo deriva la identidad y cómo sale del motor.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — arquitectura de la base, responsabilidades por capa y flujo IPC. Describe el layout previo al split en crates.
- [`docs/bible/PROJECT_BIBLE.md`](docs/bible/PROJECT_BIBLE.md) — definición del producto, principios y límites.
- [`docs/bible/ROADMAP.md`](docs/bible/ROADMAP.md) — fases, criterios de aceptación y estado de entrega.
- [`docs/rfc/RFC-001-refactor-grpc.md`](docs/rfc/RFC-001-refactor-grpc.md) — refactor a capas y transporte gRPC. Estado: Proposed.
- [`docs/rfc/RFC-002-canonical-ir.md`](docs/rfc/RFC-002-canonical-ir.md) — IR canónico, identidad y procedencia. Estado: Proposed.
- [`docs/rfc/RFC-SERIES-MAP.md`](docs/rfc/RFC-SERIES-MAP.md) — mapa de la serie de RFCs, dependencias y propiedad de cada tema.
- [`docs/bible/decisions/`](docs/bible/decisions/) — ADRs, incluidos ADR-030 a ADR-034 del refactor actual.
- [`docs/ENGRAM.md`](docs/ENGRAM.md) — memoria del proyecto con Engram: el workflow de sincronización, el checklist de PR y las reglas de privacidad. El store (`.engram/`) no se versiona.
- [`docs/codegraph-vendored-subset.md`](docs/codegraph-vendored-subset.md) — estudio de diseño sobre vendorizar un subconjunto de CodeGraph en lugar de forkearlo; atañe al trabajo de frontends de lenguaje y todavía no está adoptado.

---

## Estado del proyecto

El split del workspace en capas está hecho: seis crates, un solo lockfile en la raíz y el host Tauri en `apps/desktop/src-tauri`, el único lugar donde aparece `tauri`. Ese host consume cuatro crates del workspace —`architecture-domain`, `architecture-models`, `architecture-application` y `architecture-infrastructure`— y ya no carga las dependencias técnicas que las capas se llevaron. `architecture-domain` compila con `serde` como única dependencia normal y no tiene reloj; el módulo de identidad vive en `architecture-ir`. La app de escritorio se verificó arrancando con una ventana real y con un build de debug que renderiza sin conexión. Lo que sigue es lo pendiente: el IR canónico está diseñado en RFC-002 y hoy solo existe su módulo de identidad; `architecture-transport-grpc` es un stub. Todavía no existen el transporte gRPC, los frontends de lenguaje, el motor del grafo ni la vista de grafo. No hay release ni versión estable. La CSP es restrictiva, la capability es `core:default` y el indexado no ejecuta código del proyecto.

---

## Contribuir

Abrí un issue o un pull request con un caso concreto y su evidencia: un workspace, una entrada, el resultado observado y el esperado. Los RFC están en estado Proposed, así que una crítica al diseño que nombre el documento y la sección es más útil que una opinión general. No hay CLA ni gobernanza formal: la revisión es técnica y se apoya en los tests. Si cambiás comportamiento, agregá el test que lo cubre y actualizá la documentación que lo describe. La memoria del proyecto se sincroniza con Engram antes de abrir un pull request, y el store (`.engram/`) no se versiona: un PR sin el sync al día llega a revisión sin el contexto en el que se tomó la decisión. El workflow exacto, el checklist de PR y las reglas de privacidad están en [`docs/ENGRAM.md`](docs/ENGRAM.md).

---

## Licencia

MIT. La licencia está declarada como `MIT` en `[workspace.package]` de `Cargo.toml` y en `package.json`; el texto completo está en [LICENSE](LICENSE).

---

architecture-ide — Understand what you build.
