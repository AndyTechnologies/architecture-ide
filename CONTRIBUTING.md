# Contribuir a architecture-ide

Estas son las obligaciones del repositorio, no recomendaciones. Cada una lleva la razón que la
produjo.

## 1. Propuesta antes de implementar

Ninguna funcionalidad se implementa sin una propuesta documentada y aprobada antes de escribir
código. El artefacto es un RFC en `docs/rfc/` cuando es un diseño —siguiendo la serie existente, con
su lugar asignado en `docs/rfc/RFC-SERIES-MAP.md`— o un ADR en `docs/bible/decisions/` con su fila
en `docs/bible/DECISIONS.md` cuando es una decisión y no un diseño.

Un pull request no es una aprobación: manda el estado del documento. `RFC-001` y `RFC-002` llevan en
su cabecera que están `Proposed` y que no autorizan implementación, así que un documento que nadie
revisó no cuenta como acuerdo y "as discussed" no es una respuesta. Quién aprueba qué está en
`docs/rfc/RFC-002-canonical-ir.md` §14.4, y `docs/bible/DECISIONS.md` registra el resultado tanto en
su tabla como en `## Change policy`, que exige llevar todo cambio de una decisión aceptada al dueño
del proyecto antes de implementarlo. Una propuesta rechazada o todavía en discusión no es un permiso
implícito para empezar: se sigue discutiendo hasta que hay una respuesta, y la respuesta es lo que
habilita el código. El tamaño pequeño no es una excepción: un cambio de veinte líneas que decide
algo sin documento también invierte el orden.

La razón es este repositorio, no una ceremonia. Acá hay una serie de RFCs con propiedad por área
(`docs/rfc/RFC-SERIES-MAP.md` §3), un IR canónico todavía en diseño
(`docs/rfc/RFC-002-canonical-ir.md`) y una tesis de determinismo que el contrato tiene que
sostener. El código que llega antes que su diseño obliga al diseño a parecerse al código, y desde
ese momento el documento deja de ser la decisión y pasa a ser su descripción.

Dos hechos de hoy, para que la regla no se lea como si describiera algo ya resuelto.
`docs/rfc/RFC-006-consumer-agnostic-contract.md` también está `Proposed`, y no es uno de los cuatro
documentos de la serie porque `docs/rfc/RFC-SERIES-MAP.md` no le asignó área. Y el refactor de
RFC-001 está implementado hasta F7 en el árbol mientras su documento sigue `Proposed`: la autorización
que habilitó esas fases no está registrada en el RFC, y la decisión 4 de L3 de
`odd/tasks/refactor-grpc-and-layering.md` solo autoriza F0.2 "with no code change". Que el código
exista no convierte la propuesta en aprobada; la deuda con nombre está en `AGENTS.md` §5, punto 4.

## 2. Sync de Engram antes de abrir un pull request

Todo pull request corre el sync de Engram antes de abrirse, para que todo el equipo trabaje sobre el
mismo contexto del proyecto:

```bash
engram sync --import        # al empezar, después de git pull
engram sync                 # al terminar
git add .engram/ && git commit -m "sync engram memories"
engram sync --status        # sin chunks pendientes de importar
```

`.engram/` viaja en el commit de la rama, y `.engram/chunks/` y `.engram/manifest.json` no se
editan a mano. El workflow completo, el checklist de PR y las reglas de privacidad están en
`docs/ENGRAM.md`.

La razón: la memoria del proyecto se versiona en el repositorio, y lo que no viaja al repositorio
no existe para el resto del equipo. Un pull request sin el sync llega a revisión sin el contexto
en el que se tomó la decisión.

## 3. El contrato es de este repositorio

`proto/architecture/v1/` es la única fuente de verdad del contrato de negocio. Un contrato
externo se analiza, no se adopta: si cubre algo que el nuestro no cubre, eso se convierte en una
propuesta acá, con nuestros nombres y nuestra forma. Un `.proto` ajeno no entra como base, aunque
sea más completo.

Dos reglas del contrato no se negocian:

- **Un valor que necesita orden no se declara como `map` de protobuf.** `MetadataMap` es un
  mensaje de entradas repetidas, no `map<string, MetadataValue>`, porque un `map` serializa en
  orden indeterminado y el contrato de determinismo exige que metadatos iguales produzcan bytes
  iguales.
- **El código generado no se edita a mano.** El Rust se genera en cada build desde `proto/` y no
  se commitea; el TypeScript de `src/lib/grpc/generated/` se regenera con `bun run proto:gen`, así
  que una edición manual ahí la sobrescribe la próxima corrida.

La razón: el contrato es la superficie que cruza el proceso. Una segunda definición, aunque sea
correcta, crea dos verdades y ninguna es la del repositorio. Las reglas completas —numeración de
campos que no se reutiliza, enums con centinela `*_UNSPECIFIED`, tipos well-known para instantes y
ausencia explícita con `optional`— están en `proto/README.md`.

## 4. El motor no depende del frontend

El producto es el motor; la interfaz es un consumidor entre varios posibles. La razón y el alcance
están en `docs/PRODUCT_BOUNDARY.md`.

La regla dura: un cambio que haga que la capa de aplicación, el dominio o el contrato dependan de
un frontend concreto se rechaza al verlo. Hoy el único manifiesto que declara `tauri` es
`apps/desktop/src-tauri/Cargo.toml` (ADR-031, decisión 3), y el gate
`cargo tree -p architecture-domain -i tauri` no lista ningún árbol: termina con el error
`package ID specification 'tauri' did not match any packages` y exit 1, que es la misma prueba por
el otro lado —`tauri` no está en el grafo de compilación del dominio— y no un gate roto.

Estado de hoy, en la misma dirección: el transporte de negocio ya es gRPC y corre en el host
(F6/F7), pero el WebView todavía no lo consume (F8) y el canal IPC del host sigue llevando 12
comandos de negocio en ventana de deprecación más la demo de estadísticas. El gate estático que los
retira es F9 (`docs/rfc/RFC-001-refactor-grpc.md` §11).

## 5. Unidades de revisión

Un pull request ronda las 400 líneas cambiadas y cubre un solo asunto. Los tests y la
documentación viajan con el comportamiento: no se dejan para el pull request siguiente.

Un refactor que mezcla un renombre, una capacidad nueva y un cambio de autoridad se divide. Si una
unidad de revisión pasa de largo ese tamaño, se dice en el documento de la tarea y se explica por
qué, como hace `odd/tasks/phase-01-workspace-discovery.md` con dos de sus slices.

La razón es el revisor: tiene que poder sostener el ramal entero en la cabeza para revisarlo con
evidencia y no con confianza. Un pull request de 2000 líneas no es una cortesía con su tiempo, es
una demanda de revisión superficial.

## 6. Verificación antes de pedir revisión

El repositorio no tiene CI: no existe archivo de workflow, así que ningún gate se ejecuta solo
(RFC-001, hallazgo H15). Los gates se corren desde la raíz del repositorio antes de pedir
revisión:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

bun run test
bun run typecheck
bun run lint
```

La generación de proto se verifica aparte: `bun run proto:gen` dos veces, y la segunda corrida
tiene que dejar limpio `git diff --exit-code -- src/lib/grpc/generated`, porque esa salida está
commiteada y el build del frontend no depende de tener `protoc` instalado. Del lado de Rust el
código generado no se commitea: lo produce el build, y el comando que lo demuestra es
`cargo build -p architecture-transport-grpc`, que genera desde `proto/` (y por eso necesita `protoc`).

Los gates del grafo de crates —los `cargo tree` que prueban cada borde y cada borde prohibido— son
los de `AGENTS.md` §6; este documento no fija una segunda lista.

Un subagente o una corrida parcial nunca ejecuta los comandos cargo de todo el workspace: usa
`-p <crate>` y reporta exactamente lo que corrió y con qué resultado. La razón es que una corrida
parcial no ve el workspace, así que su verde no es evidencia del gate completo; el gate completo lo
corre quien integra, y es el único que puede afirmarlo.

## 7. Cómo se registra el trabajo

El trabajo se registra en `odd/tasks/<feature>.md`, con la forma que ya tienen los documentos que
están ahí:

- `## Specs` — las especificaciones numeradas (S1, S2, …), citando el pedido verbatim cuando
  corresponde.
- `## Tasks` — las tareas numeradas, cada una apuntando a la spec que satisface.
- `## Log` — una entrada por avance, con los comandos exactos y el resultado observado.
- **El commit que sostiene cada tarea, como evidencia.** `odd/tasks/phase-01-workspace-discovery.md`
  lo registra en su tabla `## Delivery slices` (commit, alcance y líneas de cada slice) y en el
  `Commit: see Log` de su primera tarea.

La razón: sin el registro, la revisión tiene que reconstruir por qué el cambio es el que es. El log
es lo que permite leer una decisión sin la sesión que la produjo, y lo que hace verificable la
frase "esto ya está hecho".

## Dónde vive la autoridad

Este orden es el mismo de `AGENTS.md` §2; si una lectura de los dos no coincide, manda el de
`AGENTS.md` §2 y esta tabla se corrige.

| Ruta | Qué manda |
| --- | --- |
| `proto/` | el contrato de negocio |
| `docs/rfc/` | la serie de diseño: `docs/rfc/RFC-001-refactor-grpc.md` y `docs/rfc/f0.2/` para el transporte y las capas; `docs/rfc/RFC-002-canonical-ir.md` para el IR. RFC-003 (frontends de lenguaje), RFC-004 (análisis) y RFC-005 (proyecciones) tienen área asignada en `docs/rfc/RFC-SERIES-MAP.md` §3 y todavía no tienen documento; `docs/rfc/RFC-006-consumer-agnostic-contract.md` existe como `Proposed` y su área todavía no está asignada. |
| `docs/bible/DECISIONS.md` + `docs/bible/decisions/` | el registro de decisiones. Desde ADR-030 el archivo y su fila comparten identificador; los archivos `ADR-001`..`ADR-007` usan una numeración propia que no coincide con las filas del registro que llevan esos mismos números, así que se cita la ruta del archivo. |
| `odd/tasks/` | el registro de trabajo: `## Specs`, `## Tasks` y `## Log`, con los comandos exactos y lo medido |
| `CONTRIBUTING.md` | las siete obligaciones, los gates y la forma de registrar el trabajo |
| `docs/PRODUCT_BOUNDARY.md` | la frontera motor/consumidor y sus preguntas abiertas |
| `docs/bible/ROADMAP.md` | solo las fases de producto y la definición de release, que el resto no decide (`docs/rfc/RFC-SERIES-MAP.md` §6). No manda sobre el contrato ni sobre la arquitectura. |

Todo lo demás es referencia sin autoridad. `docs/codegraph-vendored-subset.md` es un estudio de
diseño que no se adoptó, y `docs/ARCHITECTURE.md` describe el layout previo al split en crates. Se
leen, no se citan como decisión.
