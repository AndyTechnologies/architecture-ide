# Contribuir a architecture-ide

Este documento es el contrato de la contribución: lo que asume quien contribuye, lo que puede esperar
a cambio y lo que se rechaza. No recorre el repositorio ni informa su estado: un contrato que depende
del estado de otro documento caduca cuando ese documento cambia, y uno que miente es peor que uno
corto, porque cada frase de acá tiene que seguir siendo cierta cuando todo lo demás se reescriba.

**El flujo no se repite acá.** Declarar el issue, señalar que se empieza, una rama por issue, un PR
por issue, el trabajo no declarado, las etiquetas, los dueños y las plantillas son de
`docs/WAY-OF-WORKING.md`; acá queda solo lo que ese flujo no decide.

## 1. Una propuesta es un artefacto con estado propio, no un pull request

El flujo exige una propuesta escrita y aprobada antes de implementar; falta decidir qué la vuelve
autoritativa.

- **Un diseño** es un RFC en `docs/rfc/` con su área asignada en `docs/rfc/RFC-SERIES-MAP.md`, que es
  el índice de la serie: ahí se lee qué área decide cada documento, qué no puede decidir y quién la
  aprueba.
- **Una decisión** es un ADR en `docs/bible/decisions/` con su fila en `docs/bible/DECISIONS.md`, que
  es el registro de decisiones y su política de cambio.

**El estado vive en la cabecera del propio documento.** Se lee el campo de estado del artefacto y nada
más: la conversación que lo rodea, el issue donde se discutió y el código que ya existe no dicen si
está autorizado. **Un pull request mergeado no es un documento aceptado**: son dos actos distintos, con
dueños distintos, y el segundo puede llegar después del primero o no llegar nunca. "Como acordamos" no
autoriza nada.

La razón es este repositorio: el código que llega antes que su diseño obliga al diseño a parecerse al
código, y desde ese momento el documento deja de ser la decisión y pasa a ser su descripción. Un
repositorio que deriva su autoridad de lo que ya está en el árbol no puede rechazar nada.

## 2. Cuando tu propuesta contradice algo ya aceptado

No se resuelve escribiendo el diseño nuevo como si lo anterior no existiera: se resuelve nombrando el
conflicto. El mecanismo está documentado en `docs/rfc/RFC-SERIES-MAP.md`, en la sección de revisión y
aprobación, y consiste en una entrada explícita que nombra el documento de arriba, la sección, la
afirmación exacta que se contradice, el reemplazo propuesto y la consecuencia sobre lo ya aceptado.

El invariante que no se negocia: **una decisión aceptada no se retro-edita.** No se reescribe en su
lugar, no se parafrasea para que diga lo nuevo, no se sobrescribe en silencio: la enmienda o la
sustitución las hace su dueño, y mientras no las haga, la decisión sigue diciendo lo que decía. Para
el registro de decisiones, esa autoridad es su política de cambio, en `docs/bible/DECISIONS.md`.

La razón: una decisión que cualquiera puede editar desde abajo no decide nada, y el próximo lector no
distingue lo aprobado de lo que alguien quiso que se hubiera aprobado.

## 3. El contrato es de este repositorio

`proto/architecture/v1/` es la única fuente de verdad del contrato de negocio. Un contrato externo se
analiza, no se adopta: si cubre algo que el nuestro no cubre, eso se convierte en una propuesta acá,
con nuestros nombres y nuestra forma, aunque el de afuera sea más completo. Una segunda definición crea
dos verdades y ninguna es la de este repositorio.

Tres reglas no se negocian: el contrato cruza el proceso y el determinismo se verifica sobre bytes.

- **Un valor que necesita orden no se declara como `map` de protobuf.** Un `map` serializa en orden
  indeterminado; un mensaje de entradas repetidas, ordenado por clave, produce los mismos bytes para
  los mismos datos. `MetadataMap` está escrito así, y cambiarlo por un `map` rompe la tesis del
  proyecto, no una convención de estilo.
- **El código generado no se edita a mano.** El Rust lo produce el build desde los `.proto` y no se
  commitea; el TypeScript de `src/lib/grpc/generated/` lo regenera el comando de generación y sí se
  commitea. Una edición manual pasa el build local y desaparece en la corrida siguiente, así que el
  diff que sobrevive es el correcto y el que se pierde era el que se veía bien.
- **Los `.proto` son la única fuente.** El cambio de contrato es un cambio de `.proto` primero y un
  diff generado después; nunca al revés.

Las reglas de forma del contrato —numeración de campos que no se reutiliza, centinelas de enum, tipos
well-known para instantes, ausencia explícita— y los comandos de generación están en `proto/README.md`.

## 4. El motor no depende del consumidor

El producto es el motor; la interfaz es un consumidor entre varios posibles. Qué es reemplazable, qué
no y qué preguntas siguen abiertas está en `docs/PRODUCT_BOUNDARY.md`.

La regla dura: **un cambio que haga que el dominio, la capa de aplicación o el contrato dependan de un
frontend concreto se rechaza al verlo.** No es preferencia de estilo: es la condición para que cambiar
de cliente no sea reescribir el motor, y un borde que nadie ejecuta es una intención. Los bordes se
prueban con los gates de grafo de crates que enumera la sección de verificación de `AGENTS.md`, que es
la única lista de esa prueba.

## 5. Verificación antes de pedir revisión

Los gates se corren desde la raíz del repositorio antes de pedir revisión, y se reportan con su
resultado observado:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

bun run test
bun run typecheck
bun run lint
```

La generación del contrato se verifica aparte, porque el código generado también es parte del cambio:
`bun run proto:gen` dos veces y la segunda corrida tiene que dejar limpio
`git diff --exit-code -- src/lib/grpc/generated`, porque esa salida está commiteada. Del lado de Rust,
el generado no se commitea: lo produce el build, y el comando que lo prueba es
`cargo build -p architecture-transport-grpc`, que necesita `protoc`.

**La verificación es tuya antes del primer push.** Si el repositorio automatiza gates, es una segunda
opinión sobre lo que ya corriste, no el primer lugar donde te enterás de que algo no compila. Y una
corrida parcial no es el gate completo: un subagente usa `-p <crate>` y reporta qué corrió; el gate del
workspace lo corre quien integra.

**El store de Engram no se versiona.** `.engram/` está en `.gitignore` y no entra en el diff: la
memoria se sincroniza entre las personas antes de abrir el pull request, y su mecánica es de
`docs/ENGRAM.md`. Un store commiteado deja estado de runtime en el diff y en la historia.

## 6. Unidades de revisión

Un pull request ronda las 400 líneas cambiadas y cubre un solo asunto; un refactor que mezcla renombre,
capacidad nueva y cambio de autoridad se divide. Los tests y la documentación viajan con el
comportamiento. Si una unidad pasa de largo el tamaño, se dice en la tarea y se explica por qué.

La razón es el revisor: tiene que sostener el ramal entero en la cabeza para revisarlo con evidencia y
no con confianza. Dos mil líneas no son cortesía con su tiempo, son una demanda de revisión superficial.

## 7. Cómo se registra el trabajo

El trabajo se registra en `odd/tasks/<feature>.md`, con la forma que ya tienen los documentos que
están ahí: `## Specs` con las especificaciones numeradas y el pedido verbatim cuando corresponde,
`## Tasks` con las tareas numeradas apuntando a la spec que cumplen, y `## Log` con una entrada por
avance, los comandos exactos y el resultado observado. **El commit que sostiene cada tarea es evidencia
y se registra ahí**: qué commit, qué alcance y cuántas líneas. Un log sin commits es una narración.

La razón: sin el registro, la revisión tiene que reconstruir por qué el cambio es el que es. El log
permite leer una decisión sin la sesión que la produjo y hace verificable la frase "esto ya está
hecho".

## 8. Cuando el contrato no se cumple

Un pull request que salta la propuesta, o mezcla asuntos, o llega sin verificar, **se pide cambiar; no
se mergea con una nota**. Eso no es una sanción, es la revisión funcionando: el revisor puede devolver
el cambio, pedir el issue o el gate que falta, o pedir que el diseño se separe de la implementación.

La razón: un merge con una nota deja en la historia un cambio que el contrato no autorizaba, y desde
ahí el contrato describe lo que se toleró. La única forma de que una obligación siga siendo una
obligación es que su incumplimiento tenga una consecuencia observable.

## 9. Qué no decide este documento

Si una de estas preguntas aparece en una revisión, se responde con el documento que la posee: este no
la responde ni la duplica, porque una segunda respuesta es una segunda verdad.

- **El contexto del proyecto, la arquitectura y el estado actual**: `README.md` y `AGENTS.md`.
- **Qué área de diseño decide qué, y quién la aprueba**: `docs/rfc/RFC-SERIES-MAP.md`.
- **El estado de cada decisión y quién la cambia**: `docs/bible/DECISIONS.md` y
  `docs/bible/decisions/`; las fases de producto y el release, `docs/bible/ROADMAP.md`.
- **La mecánica del contrato**: `proto/README.md`.
- **La frontera motor/consumidor y sus preguntas abiertas**: `docs/PRODUCT_BOUNDARY.md`.
- **El flujo de trabajo**: `docs/WAY-OF-WORKING.md`; la mecánica del store, `docs/ENGRAM.md`.
