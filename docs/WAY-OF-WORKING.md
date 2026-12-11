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
| Antes de abrir el PR, si la rama agregó o modificó documentación | el gate de §8, con su salida en el cuerpo del PR |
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

## 8 · Si el PR toca documentación, el gate se corre y se pega

Agregar o modificar documentación deja dos obligaciones, y las dos se ven en la misma corrida.

**Primera: el gate se corre, siempre.** Desde la raíz del repositorio, sobre la rama tal como va a
entrar:

```bash
python3 scripts/check-docs.py
```

No es un chequeo de ortografía ni de estilo. Compara el registro de decisiones
(`docs/bible/DECISIONS.md`) con los ADR de `docs/bible/decisions/` en el rango donde fila y archivo
comparten identificador uno a uno, exige que no haya identificadores repetidos y que cada fila tenga
su archivo y cada archivo su fila, y resuelve contra el árbol las citas `path:line` de los documentos
vigentes. Cada cita declara ahí mismo el sha256 de lo que espera encontrar
(`path:line@sha256:<16 hex>`), y el gate lo compara con las líneas tal como están: si el contenido
cambió, el hallazgo trae el hash esperado, el que hay ahora y la línea como se lee, porque decidir si
sobra la frase o la cita es de quien revisa. Una cita que el gate puede fijar —la que resuelve y
nombra ocho líneas como mucho— y que no trae hash es un hallazgo, no un pendiente. Sale `0` si no hay
violación exigible, `1` si hay al menos una y `2` si el árbol cambió de forma y el gate no pudo
evaluarlo; el `2` se arregla en el parser, no relajando la comprobación.

**Segunda: el PR muestra la salida.** Va en el cuerpo, bajo la sección de verificación de la plantilla
(`.github/pull_request_template.md`), y el checklist de esa plantilla trae una casilla condicional que
la pide cuando la rama tocó documentación. Se muestran tres cosas:

- **el comando** que se corrió, exacto;
- **su código de salida**;
- **la salida entera**, no un resumen de ella.

Un PR que dice "corrí el gate" no informa nada: el revisor no puede distinguir una corrida limpia de
una que nunca ocurrió, y la única forma de que la obligación sea una obligación es que su resultado
sea legible por quien revisa.

Desde que CI corre este gate (`.github/workflows/ci.yml`, job `docs`), esa salida no es la prueba: la
prueba es la corrida del PR, y un PR cuyo cuerpo dice `exit 0` mientras CI está en rojo está
demostrando lo contrario de lo que afirma. La corrida a mano y la salida pegada son el respaldo
—dicen qué decía la rama cuando el PR se abrió, no qué va a decir CI cuando termine—, y se siguen
pidiendo porque el revisor las lee en el cuerpo del PR, sin esperar a que termine un job.

La salida entera importa sobre todo por la tercera comprobación, la de citas `path:line`: se exige por
defecto desde #62, así que un hallazgo no marcado sale con código de salida `1`. Un PR que pega sólo
un `exit 0` está escondiendo justamente eso. Por eso **los hallazgos se pegan también**, con qué se
hace con cada uno: corregir la cita, corregir el documento que la hace, o marcarla con
`<!-- check-docs: intentional-dead-citation -->` y decir por qué esa ruta no está en este árbol. El
modo informe —C3 imprime lo que encuentra y no toca el código de salida— se pide con `--report-c3`,
que es la salida explícita para un árbol en medio de una migración y no lo que corre el PR.

**Lo que el gate no cubre** se dice acá para que nadie lo dé por cubierto: no verifica afirmaciones en
prosa sobre el estado del repositorio —un archivo "que no está en `main`", una rama, un merge—, ni
fechas tomadas del autor de un commit en lugar del merge, ni referencias volátiles de PR, ni cuerpos
de issues que describen un árbol que ya cambió, ni un documento que se declara propuesta mientras
otro lo cita como vinculante. Tampoco resuelve una cita cuyo primer segmento no es una entrada de
primer nivel del árbol, ni las de un documento con banner histórico —sus rutas están muertas a
propósito—, ni las que están dentro de un bloque de código, que son transcripciones de mediciones
viejas. Ni puede decidir si el hash de una cita corresponde a la línea de la que habla la frase: una
cita fijada a la línea equivocada, o vuelta a fijar en serie sin leerla, coincide y pasa. Todo eso
queda en la revisión.

La razón es la misma de siempre: un gate que promete más de lo que comprueba enseña a confiar en lo
que nadie miró. Desde #30 el gate corre en CI y la corrida a mano es el respaldo; declarar el alcance
real es lo que lo mantiene creíble.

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
