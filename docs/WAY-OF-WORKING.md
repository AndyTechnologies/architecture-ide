# Forma de trabajo — issue primero

> **Estado: aceptada — 2026-12-09.** Vinculante desde su aceptación: es el flujo que cita
> `CONTRIBUTING.md`. Se propuso el 2026-12-07 y el owner la aceptó el 2026-12-09; la propuesta queda
> como historia, no como estado.

Una sola regla, y de ella salen las demás:

> **Nada empieza sin un issue declarado, y nada se trabaja en silencio.**

Esto existe por un incidente concreto: el 2026-12-06 y 07, dos personas produjeron documentos
correctos en paralelo —uno el kit y el análisis de CodeGraph, el otro F1 a F7 y el cambio de
transporte— y cada uno ignoraba lo que el otro ya había decidido. No fue un error de contenido, fue
un error de **coordinación**: nadie declaró qué estaba haciendo ni cuándo lo empezaba. Este
documento cierra ese hueco, no la discusión.

---

## Los dos momentos

El flujo tiene exactamente dos actos obligatorios. El resto es trabajo normal.

| Momento | Cuándo | Qué |
|---|---|---|
| **1 · Declarar** | antes de planificar o escribir nada | abrir el issue |
| **2 · Señalar** | en el minuto en que se empieza | asignarlo y comentar el plan |

---

## 1 · Declarar, antes de planificar

Antes de planificar o de escribir la primera línea —código, documento, RFC, ADR, cambio de
contrato, análisis— se abre un issue con la plantilla de tarea.

**Un issue = un tema.** Si el tema ya tiene issue, se comenta ahí; no se abre un segundo. Dos
issues para lo mismo es cómo empieza la confusión que este documento quiere evitar.

El issue declara, como mínimo:

- **Objetivo** — qué queda resuelto cuando esto termina, en una frase.
- **Alcance** — qué archivos, crates o documentos toca.
- **Fuera de alcance** — lo que explícitamente *no* entra, para que no se discuta después.
- **Criterio de terminado** — cómo se sabe que está hecho, verificable.
- **Cómo se verifica** — el comando, el test o el documento que lo prueba.

Aplica a **todo**: features, refactors, bugs, documentación de decisión, cambios de contrato y
análisis de terceros. Un issue sin criterio de terminado no está declarado: está insinuado.

Nace con la etiqueta `proposed` y así queda hasta que alguien empieza.

## 2 · Señalar, al empezar

Cuando se empieza a trabajar en el issue:

1. **Asignárselo** a quien lo trabaja.
2. Cambiar la etiqueta a `in-progress`.
3. Comentar tres líneas: la rama, el plan en dos o tres pasos, y si toca algo compartido
   (`proto/`, `architecture-domain`, `architecture-ir`, contratos).

Ese comentario es lo que ve el otro antes de abrir su editor. Sin él, dos personas pueden estar
tocando el mismo crate sin enterarse.

**Si el issue ya está asignado a otra persona, no se toca: se comenta primero.** Preguntar cuesta un
mensaje; pisar trabajo cuesta un día.

**Si se bloquea**, etiqueta `blocked` y un comentario con lo que falta: una dependencia, una decisión
en un RFC, una respuesta de una persona.

---

## 3 · Un issue, una rama, un PR

- Una rama por issue, nombrada con su número cuando se pueda: `feat/12-index-buffer`.
- El PR abre con `Closes #12`. Así el issue se cierra solo y la conversación queda enlazada.
- **El PR es la propuesta; el issue es la conversación.** El diseño se discute en el issue, la
  revisión del contenido en el PR.
- Un PR de más de ~400 líneas se parte. El tamaño no exime de la regla de arriba.

## 4 · Trabajo no declarado

Va a pasar: se abre un archivo para un cambio chico y aparece algo más grande. La regla es simple:

> Se abre el issue **antes** de la primera línea, aunque sea tarde, y el PR lo dice: *"esto no estaba
> declarado, surgió de X"*.

Declarar tarde es aceptable. No declarar no lo es, porque el otro se enteró cuando ya estaba hecho.

## 5 · Antes de empezar y antes de abrir

| Momento | Comando / lectura |
|---|---|
| Antes de escribir | `git pull` y `engram sync --import` |
| Antes de abrir el PR | `engram sync` (el store no se versiona, ver `docs/ENGRAM.md`) |
| Antes de abrir el PR, si la rama tocó un archivo de registro | la comprobación de §7 |
| Antes de proponer arquitectura | leer `docs/rfc/` y los ADR vigentes de `docs/bible/decisions/` |

El último renglón es el más caro de ignorar: escribir una propuesta sin leer las que ya están
aprobadas produce documentos correctos que contradicen la arquitectura vigente.

## 6 · Propuesta antes de implementar

Ninguna implementación arranca sin una propuesta escrita y aprobada en un PR antes: RFC propia, PR
propia, aprobación visible. Sin excepción por tamaño.

Y el corolario: **el contrato es de este repositorio**. `proto/` es la única fuente. Un contrato
externo se analiza y se traduce; no se adopta.

## 7 · Un archivo de registro no se fusiona a ciegas

Un **archivo de registro** vale por sus filas: el registro de decisiones
(`docs/bible/DECISIONS.md`), el mapa de la serie de RFC (`docs/rfc/RFC-SERIES-MAP.md`), un índice
de documentos, una tabla de ADR. Cuando `main` entra a una rama que tocó uno de esos archivos, git
puede resolver el conflicto quedándose con un lado, y el merge no muestra diff: la pérdida no
aparece en ninguna revisión.

Antes de abrir el PR, leer qué líneas de esos archivos elimina la rama respecto de `main` y
justificar cada una:

```bash
git diff origin/main -- docs/bible/DECISIONS.md docs/rfc/RFC-SERIES-MAP.md | grep '^-' | grep -v '^---'
```

Cada línea que empieza con `-` es contenido que `main` ya tenía y este PR borra. Si es una fila que
agregó otra PR, la rama la perdió al fusionar: se restaura antes de abrir. Si el comando no imprime
nada, no hay nada que justificar.

Entre el 2026-12-07 y el 2026-12-08 pasó exactamente eso: dos merges resolvieron `DECISIONS.md` con un
solo lado y las filas `Accepted` de ADR-030 a ADR-034 desaparecieron de `main` sin un diff que
alguien leyera (ver `odd/tasks/refactor-grpc-and-layering.md`, L38).

---

## Etiquetas del flujo

| Etiqueta | Significa | Quién la pone |
|---|---|---|
| `proposed` | declarado, nadie trabajando todavía | quien abre el issue |
| `in-progress` | alguien está trabajando ahora | quien empieza |
| `blocked` | no puede avanzar; el comentario dice qué falta | quien se bloquea |
| `review` | el PR está abierto y espera revisión | quien abre el PR |

El resto de las etiquetas (`bug`, `documentation`, `enhancement`, …) es clasificación, no estado.

## Los dueños del proyecto

| Cuenta | Rol | Acceso |
|---|---|---|
| **AndyTechnologies** | owner del repositorio, mantenedor | administrador |
| **pazos-dev** | co-dueño del motor y la documentación | escritura (push) |

Los dos tienen permiso de escritura, y `main` acepta cambios sólo por PR. Las decisiones de
arquitectura se aprueban con la revisión del otro, no por mayoría ni por antigüedad: **una
propuesta se sostiene con evidencia o no se sostiene**.

## Plantillas y propiedad

| Archivo | Para qué |
|---|---|
| `.github/ISSUE_TEMPLATE/task.md` | declarar un issue con los cinco campos |
| `.github/pull_request_template.md` | checklist del PR: issue, sync, test, tamaño |
| `.github/CODEOWNERS` | los dos dueños como revisores por defecto |

**Si no sabés en qué tema cae algo, abrí el issue igual** con la etiqueta `question`. Un issue de más
cuesta un minuto; un trabajo paralelo no declarado costó dos días y una PR cerrada.
