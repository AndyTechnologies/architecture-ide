# Capas — las cuatro capas y el grafo de crates

> **Estado: aceptada — 2026-12-09.** Vinculante desde su aceptación: es la autoridad del vocabulario
> de capas. Se propuso el 2026-12-08 y el owner la aceptó el 2026-12-09; la propuesta queda como
> historia, no como estado.

- **Issue:** #38 — el vocabulario de capas no tenía documento canónico.
- **Base:** `main` — `68bd3de` al escribirse, `8f19da9` tras rebasear. Las salidas de §4 se corrieron
  sobre la base y se re-corrieron después del rebase: no cambiaron.
- **Fecha:** 2026-12-08.
- **Actualizado:** 2026-12-09 — G6 y G9 se re-corrieron sobre el árbol con la arista
  `transport-grpc → models` ya retirada (issue #40, Q1). Las demás salidas de §4 son las de la base y
  no cambian con este retiro.
- **Actualizado:** 2026-12-10 — G4 se re-corrió otra vez sobre el árbol con la segunda gramática
  (`tree-sitter-typescript`, RFC-003 §8.9, issue #63 T4): la salida de G4 lleva esa línea y su lista
  esperada nombra las dos gramáticas. G3 no se movió: el frontend de TypeScript vive en la capa 1 y
  `architecture-application` sigue sin nombrar ningún parser. Las demás salidas no cambian.
- **Cómo se reproduce una salida de §4:** desde la raíz del repositorio, el mismo comando que figura
  en el gate, con las rutas relativas al clon: `cargo tree … | sed "s|$PWD/||g"`. `cargo tree` imprime
  la ruta absoluta de quien lo corre; sin ese `sed`, la salida citada depende del checkout. Las
  versiones son las que resuelve el `Cargo.lock` de la base.
- **Relación con la PR #18:** `AGENTS.md` —el mapa de agentes— y `CONTRIBUTING.md` están en `main`
  desde que la PR #18 se mergeó, el 2026-12-09. Este documento sigue siendo el vocabulario de capas
  que ese mapa cita, y `AGENTS.md` §4 es el lugar donde se lee.
- **Alcance:** las cuatro capas, qué crate vive en cada una, la regla de dirección y un gate por regla. No cambia código, manifiestos, protos ni ninguna tabla de aristas existente.
- **Autoridad de lo que se cita:** `docs/rfc/RFC-SERIES-MAP.md` §3 decide quién es dueño de qué; ADR-031 y `docs/rfc/RFC-001-refactor-grpc.md` §6.2 son dueños de las aristas de compilación; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 es el grafo medido del refactor.

Este documento no inventa un vocabulario nuevo. Usa los cuatro nombres que ya existen en los
documentos vigentes —dominio, motor/core, transporte, aplicación/presentación— y les pone la
numeración del owner: capa 0 a capa 3. La numeración es de este documento; las aristas siguen
siendo de las tablas que las declaran.

## 1. Las cuatro definiciones

Las definiciones las fijó el owner en el issue #38. Son la fuente de verdad de este documento: la
tabla de §2 las aplica y no las reinterpreta. Se reproducen literalmente, sin tildes; el original no
las trae y no se corrigen.

> S1: Capa 0 ── "Capa de dominio, es la encargada de definir los tipos y logica del negocio, no depende de ninguna capa superior, y normalmente es la fuente de la verdad en un sistema que implementa Clean/Hexagonal architecture."

> S2: Capa 1 ── "Capa del motor/core, es la encargada de implementar los tipos y logica centrales del producto, utilizando las decisiones y tipos de la capa del dominio. Es la encargada de definir el nucleo del sistema sin conocer a su consumidor, por lo que normalmente define interfaces agnosticas a la capa de transporte y de presentacion."

> S3: Capa 2 ── "Capa de transporte, es la capa encargada de utilizar lo definido en las capas de dominio y del motor para preparar una interfaz ahora si pensada para el transporte (en nuestro caso, gRPC). Muchas veces contiene adapters, logica que solo es necesaria para el transporte, definiciones extras tipo domain pero que solo aplican al transporte y demas. Esta capa es donde normalmente se prepara todo el servidor para que otros consumidores lo utilicen."

> S4: Capa 3 ── "Capa de aplicacion/presentacion, en esta capa es donde llegan los frontends, en nuestro caso especifico, esta capa esta siendo la app de Tauri, pero en un futuro puede cambiar. Esta app consume la capa 2 de transporte mediante nuestro servicio gRPC, aunque internamente tambien puede llegar a tener su propia arquitectura por capas o demas. Por ejemplo, Zed entraria en esta capa, pero Zed internamente tambien tiene su propia arquitectura. Es la ultima capa de todas, por lo que normalmente no presta servicio a ninguna capa superior DENTRO de nuestro modelo, dependiendo del frontend puede entenderse que si presta servicios pero no a nuestras capas."

## 2. El mapa: cada crate en una sola capa

Siete crates, una capa cada uno. La columna de evidencia es lo que se leyó para sostener la fila: el
manifiesto que declara las aristas, el archivo que muestra la responsabilidad y el gate que la
prueba.

| Capa | Crate | Razón | Evidencia |
| --- | --- | --- | --- |
| 0 | `architecture-domain` | Define los tipos y las reglas del negocio —los value objects del grafo, los identificadores, el contrato `ArchitectureGraphRepository`— y no depende de ninguna capa superior, que es exactamente S1. | `crates/architecture-domain/src/lib.rs`; `crates/architecture-domain/Cargo.toml` (una sola dependencia normal, `serde`); G1 |
| 0 | `architecture-ir` | Es la rama de identidad de la fuente de la verdad: deriva las identidades canónicas (nodo, arista, snapshot, warning) a partir de primitivas y es una hoja. Existe separada para que `architecture-domain` no cargue `blake3` ni `hex`. | `crates/architecture-ir/src/lib.rs`; `crates/architecture-ir/Cargo.toml` (`serde`, `blake3`, `hex`, `thiserror`, ningún crate del workspace); G2 |
| 1 | `architecture-application` | Declara los casos de uso y los puertos técnicos; orquesta valores del dominio a través de puertos inyectados y no nombra al consumidor ni al transporte. Es el núcleo de S2 en su mitad de contrato. | `crates/architecture-application/src/ports.rs:79,178,221,245,267,404@sha256:16b29b109a58ea0b` (los cinco puertos, incluido `ManifestAdapter`, que se movió desde el dominio el 2026-12-08, log L37, y `:404` `LanguageFrontend`, el puerto que RFC-003 §7.2 declara en esta capa); `crates/architecture-application/Cargo.toml:7,12@sha256:ff9885753a4c94ee` (`architecture-domain`, y la arista a `architecture-ir` que RFC-002 §7.2 ya permitía porque el ensamblador es de Application); G3 |
| 1 | `architecture-infrastructure` | Implementa los puertos que declara la capa 1: persistencia, filesystem, configuración, indexación y el backend `petgraph`. Es el motor concreto, no un adapter de transporte, y no conoce al consumidor. | `crates/architecture-infrastructure/Cargo.toml:13-15@sha256:6f714540a6a77ffc` (application, domain, ir; sin `architecture-models`, sin `architecture-transport-grpc`); `crates/architecture-infrastructure/src/indexing_coordinator.rs`, `src/graph/`; G4 |
| 2 | `architecture-models` | Es exactamente lo que S3 describe como "definiciones extras tipo domain pero que solo aplican al transporte": DTOs, la conversión JSON de `MetadataMap` y el render RFC3339 de `Timestamp`. Es vocabulario de frontera, no el modelo interno. | `crates/architecture-models/src/models.rs`, `crates/architecture-models/src/metadata.rs`; `crates/architecture-models/Cargo.toml:7,16-20@sha256:58c15eab2deee21b` (domain; `architecture-ir` sólo como dev-dependency); G5 |
| 2 | `architecture-transport-grpc` | Es la otra mitad de la capa: prepara todo el servidor para que otros consumidores lo usen —bind, seguridad, límites, apagado—, implementa los servicios protobuf, la conversión proto ↔ aplicación y el mapeo de errores a `tonic::Status`. | `crates/architecture-transport-grpc/src/server/`, `src/services/`, `src/conversion/`, `src/error_mapping.rs`; `crates/architecture-transport-grpc/Cargo.toml:7,20@sha256:50752173763a3692`; G6 |
| 3 | `architecture-ide` (`apps/desktop`) | Es el frontend de hoy: S4 dice que trae su propia arquitectura interna y que el arranque actual es la app de Tauri. El crate anfitrión vive en `apps/desktop/src-tauri`; el webview se sirve desde `dist`, cuyas fuentes están en `src/` en la raíz del repositorio (ver §2.3). | `apps/desktop/src-tauri/Cargo.toml:22-29@sha256:8ce5c1805130533a`; `apps/desktop/src-tauri/src/composition.rs`; `apps/desktop/src-tauri/src/lib.rs:20@sha256:da2450d6adfa8fb4`; G7, G8 |

Ninguno de los siete se movió respecto de la lectura del owner: `architecture-ir` queda en la capa 0
por la razón de §2.1 y `architecture-models` queda en la capa 2 por la razón de §2.2. Lo que el mapa
sí obliga a decir en voz alta son las tres notas que siguen.

### 2.1 Por qué `architecture-ir` está en la capa 0 y no en la capa 1

Por S2, la capa 1 se define por **usar** las decisiones y los tipos de la capa 0. `architecture-ir`
no usa ninguno: sus firmas toman sus propios structs de entrada construidos con primitivas —strings,
bytes de digest, tokens canónicos— y devuelven un `Digest` crudo o un string canónico; ningún tipo del
dominio aparece en su superficie (`crates/architecture-ir/src/lib.rs:10-15@sha256:38b0b9641f15649c`;
`crates/architecture-ir/src/identity.rs:122,175,247,303@sha256:cd970488645e5d07`). Es una hoja que hashea, no un motor que
decide. Por S1,
en cambio, la identidad es parte de la fuente de la verdad: sin identidad canónica no hay hecho
arquitectónico que las capas superiores puedan consumir. Por eso comparte la capa 0 con el dominio y
no depende de él: DR-001 prohíbe la arista en ambas direcciones y esa prohibición es lo que mantiene
la separación auditable (`docs/rfc/RFC-SERIES-MAP.md` §3).

Qué tendría que cambiar para que `architecture-ir` fuera capa 1:

- Que **usara** tipos de la capa 0. Por ejemplo, que `node_id` recibiera un `NodeId` y no las
  primitivas con las que hoy se construye el input canónico. Eso exige la arista `ir → domain`, y en
  el momento en que `ir` consume decisiones del dominio cae en S2: pasa a ser capa 1.
- La arista inversa no es una promoción. Si `architecture-domain` dependiera de `architecture-ir`,
  `ir` quedaría **por debajo** de la capa 0 —un sustrato que el modelo de cuatro capas no
  describe—, no en la capa 1. Por eso DR-001 la prohíbe y este documento no la propone.

### 2.2 La capa 2 tiene un orden interno: las formas y la superficie

La capa 2 tiene dos mitades, y una puede nombrar a la otra sin violar nada: una arista **dentro** de
la capa no es una violación.

- **Las formas** (`architecture-models`): los DTOs y las conversiones de frontera que describen lo que
  sale por el cable y que consume el anfitrión. En términos de S3, son las "definiciones extras tipo
  domain pero que solo aplican al transporte".
- **La superficie** (`architecture-transport-grpc`): el servidor, los servicios, la conversión y el
  error mapping. Es lo que S3 llama "preparar todo el servidor para que otros consumidores lo
  utilicen".

Una capa puede ordenarse internamente —una mitad nombrando a la otra— mientras ningún crate nombre
una capa superior. Esa es toda la regla: el orden interno de la capa 2 no autoriza una arista hacia
la capa 3 ni exime a la capa 2 de la prohibición sobre la capa 1. Hoy la capa 2 no se nombra a sí
misma: G6 muestra que la superficie no declara ninguna crate de su capa y G9 muestra que el único
dependiente de las dos mitades es la capa 3.

Medido el 2026-12-08, la arista `transport-grpc → models` estaba declarada y no tenía consumidor de
código: en ese crate no había ningún `use architecture_models`, y las menciones que existían eran
comentarios (`crates/architecture-transport-grpc/Cargo.toml:10@sha256:4bfa9d6b49195e12`,
`crates/architecture-transport-grpc/src/lib.rs:9@sha256:b3728525bc33056f`,
`crates/architecture-transport-grpc/src/conversion/mod.rs:16@sha256:c4bba150d3f661ce`) más la cita de RFC-001 en
`crates/architecture-transport-grpc/src/conversion/indexing.rs:238@sha256:50f53ec06802392d`. **Resuelta el 2026-12-09 (issue
#40, Q1): la arista se retiró**, en vez de darle un consumidor inventado. El manifiesto ya no declara
`architecture-models`; la conversión va de protobuf al dominio sin pasar por los DTOs, y G6 y G9 se
re-corrieron sobre el árbol sin ella. El orden interno describe una dirección posible, no una arista
obligatoria: que la capa 2 pueda ordenarse así no la obliga a hacerlo, y una arista declarada que
nadie ejerce es una afirmación falsa en el grafo de crates.

La capa 1 tiene el mismo tipo de orden interno y conviene no confundirlo con una violación:
`architecture-infrastructure` depende de `architecture-application` (`crates/architecture-infrastructure/Cargo.toml:13@sha256:798ff5e71940d367`)
porque implementa los puertos que ésta declara. Es una arista misma-capa en dirección
adaptador → puerto, la inversión de dependencias que hace testeable a la capa 1, y G4 la muestra sin
que aparezca ninguna crate de la capa 2.

### 2.3 La capa 3: el anfitrión enlaza, el frontend consume por el cable

`apps/desktop` es hoy la app de Tauri, y son dos piezas:

- El **crate anfitrión** `architecture-ide`, en `apps/desktop/src-tauri`. Es el composition root:
  construye los adapters, arranca el servidor gRPC en el mismo proceso y publica el endpoint y la
  credencial al WebView (`apps/desktop/src-tauri/src/composition.rs`,
  `apps/desktop/src-tauri/src/bootstrap.rs`, `apps/desktop/src-tauri/src/lib.rs:33@sha256:27996cd55424fe5a`). Para
  arrancar el servidor **enlaza** `architecture-transport-grpc`, y enlaza además las crates de las
  capas 0 y 1 para cablear el grafo de objetos (G7). Eso es una crate de capa 3 consumiendo capas
  inferiores: la dirección permitida.
- El **frontend** (el webview). Sus fuentes están en `src/` en la raíz del repositorio y Vite las
  compila a `dist/` (`vite.config.ts`; `apps/desktop/src-tauri/tauri.conf.json:10@sha256:77b69dd7a5e7aeb0` declara
  `"frontendDist": "../../../dist"`). El frontend **no enlaza ningún crate**: consume la capa 2 por
  el cable, con el cliente generado que vive en `src/lib/grpc/generated/`.

La fila de la capa 3 nombra las dos piezas porque S4 nombra la app, no el directorio.
La crate es una sola (`architecture-ide`); el frontend no es una crate y por eso no tiene fila
propia.

Medido, el cliente gRPC generado existe y la UI de hoy resuelve sus acciones contra el motor por el
cable: el único lugar de `src/` que lo llama es `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e`. La
medición anterior —que la UI seguía resolviendo sus acciones por la superficie de comandos Tauri
(`src/lib/tauri/commands.ts`)— era cierta cuando se escribió, el 2026-12-08, y dejó de serlo en F9
(2026-12-11): `9445c73` borró ese archivo con el demo y `94b27a8` retiró los trece comandos del
anfitrión. Qué superficie usa la UI es arquitectura interna de la capa 3: S4 dice que el frontend
puede tener la suya, y este documento no la decide (§6).

## 3. La regla de dependencia

> **Un crate puede consumir su propia capa o una inferior, nunca una superior.**

De ahí salen tres consecuencias que se aplican tal cual:

1. **La capa 3 consume la capa 2 por el cable; el frontend no enlaza ningún crate.** El crate
   anfitrión enlaza las capas 0, 1 y 2 para arrancar el servidor y cablear el grafo, y ninguna capa
   inferior enlaza al anfitrión (G8). La dirección 3 → 2/1/0 es la única que existe; la inversa no.
2. **Lo que vale es la arista de compilación, no la intención.** Una dependencia declarada cuenta
   aunque ningún `use` la ejerza, y una arista transitiva no autoriza a nombrar la crate intermedia:
   `architecture-infrastructure` ve `architecture-models` a través de `application` y aun así no lo
   declara (`crates/architecture-infrastructure/Cargo.toml:16-19@sha256:9f4a5c0cb0a694e2`). Una dependencia de desarrollo
   también es una arista de compilación para los tests y `cargo tree -e normal` no la muestra.
   **Corregido el 2026-12-10:** el ejemplo de esta consecuencia nombra una arista que el árbol ya no
   tiene. La ruta era `infrastructure → application → models` y murió en F4 (2026-12-07), cuando la
   arista `application → models` salió del manifiesto (commit `6763ee6`; la afirmación vecina se
   corrigió en la issue #41, PR #46). Los manifiestos son la autoridad:
   `crates/architecture-infrastructure/Cargo.toml` declara `architecture-application`,
   `architecture-domain` y `architecture-ir`, y `architecture-models` no está en su cierre
   transitivo; el comentario de esa dependencia lo registra con su propia nota fechada. La regla que
   la consecuencia enuncia no cambia y su ejemplo vivo es el anfitrión: alcanza `architecture-ir`
   solo de forma transitiva y por eso no lo declara (`apps/desktop/src-tauri/Cargo.toml`).
3. **Una capa no se salta hacia arriba ni "solo para un tipo".** El caso que ya existe en el
   repositorio es la arista `transport-grpc → domain`, permitida porque va hacia abajo y porque la
   superficie pública de `application` está tipada con dominio (RFC-001 §6.2, enmienda L32). La
   misma lógica no habilita `application → models`: sería 1 → 2.

## 4. Gates

Cada regla tiene un comando, una salida esperada y la salida que efectivamente se ejecutó sobre la
base. La salida no es ilustrativa: es la del árbol. Todas se muestran con las rutas relativas al clon
(ver la viñeta de reproducción en la cabecera), así que el texto vale para cualquier checkout y
cualquiera puede volver a correrlas y comparar línea por línea.

### G1 · La capa 0 no nombra ningún crate del workspace — `architecture-domain`

Comando:

```text
cargo tree -p architecture-domain --depth 1 -e normal
```

Esperado: una sola arista, `serde`; ningún crate del workspace.

Ejecutado (exit 0):

```text
architecture-domain v0.1.0 (crates/architecture-domain)
└── serde v1.0.229
```

### G2 · La capa 0 no nombra ningún crate del workspace — `architecture-ir`

Comando:

```text
cargo tree -p architecture-ir --depth 1 -e normal
```

Esperado: sólo `blake3`, `hex`, `serde` y `thiserror`; ningún crate del workspace, en particular
ninguno de la capa 0 ni de la capa 1.

Ejecutado (exit 0):

```text
architecture-ir v0.1.0 (crates/architecture-ir)
├── blake3 v1.8.9
├── hex v0.4.3
├── serde v1.0.229
└── thiserror v2.0.21
```

### G3 · La capa 1 nombra el dominio y nada más — `architecture-application`

Comando:

```text
cargo tree -p architecture-application --depth 1 -e normal
```

Esperado: `architecture-domain` y `architecture-ir`; sin `architecture-models`, sin
`architecture-infrastructure`, sin `architecture-transport-grpc`, sin `tauri`, y sin ningún parser.
La arista al IR es la que RFC-002 §7.2 permite y que RFC-003 §7.2 usa desde que el puerto
`LanguageFrontend` devuelve vocabulario de hechos.

Ejecutado (exit 0):

```text
architecture-application v0.1.0 (/home/zero/Projects/architecture-ide/architecture-ide/crates/architecture-application)
├── architecture-domain v0.1.0 (/home/zero/Projects/architecture-ide/architecture-ide/crates/architecture-domain)
└── architecture-ir v0.1.0 (/home/zero/Projects/architecture-ide/architecture-ide/crates/architecture-ir)
```

### G4 · La capa 1 no nombra ningún crate de la capa 2 — `architecture-infrastructure`

Comando:

```text
cargo tree -p architecture-infrastructure --depth 1 -e normal
```

Esperado: las crates del workspace que aparecen son `architecture-application`,
`architecture-domain` y `architecture-ir`; no aparecen `architecture-models` ni
`architecture-transport-grpc`. Entre las de terceros está `tree-sitter` con sus dos gramáticas,
`tree-sitter-rust` y `tree-sitter-typescript`: es la única capa que las nombra (RFC-003 §8.1, §8.9;
RFC-002 §8.8), no es una arista del workspace, y ningún tipo de parser cruza el puerto.

Ejecutado (exit 0):

```text
architecture-infrastructure v0.1.0 (crates/architecture-infrastructure)
├── architecture-application v0.1.0 (crates/architecture-application)
├── architecture-domain v0.1.0 (crates/architecture-domain)
├── architecture-ir v0.1.0 (crates/architecture-ir)
├── blake3 v1.8.9
├── chrono v0.4.45
├── directories v5.0.1
├── ignore v0.4.35
├── petgraph v0.8.3
├── rayon v1.12.0
├── ron v0.8.1
├── serde v1.0.229
├── serde_json v1.0.154
├── serde_yaml v0.9.34+deprecated
├── thiserror v2.0.21
├── toml v0.8.23
├── tree-sitter v0.27.2
├── tree-sitter-rust v0.24.2
└── tree-sitter-typescript v0.23.2
```

### G5 · La capa 2 no nombra ningún crate de la capa 1 — `architecture-models`

Comando:

```text
cargo tree -p architecture-models --depth 1 -e normal
```

Esperado: `architecture-domain` y las dependencias de serialización (`serde`, `serde_json`,
`chrono`); no aparecen `architecture-application` ni `architecture-infrastructure`. La arista
`architecture-ir` es sólo de desarrollo (`crates/architecture-models/Cargo.toml:16-20@sha256:733d6cf469909c4d`), va hacia
abajo y por eso no aparece con `-e normal`.

Ejecutado (exit 0):

```text
architecture-models v0.1.0 (crates/architecture-models)
├── architecture-domain v0.1.0 (crates/architecture-domain)
├── chrono v0.4.45
├── serde v1.0.229
└── serde_json v1.0.154
```

### G6 · La capa 2 no nombra `architecture-infrastructure` — `architecture-transport-grpc`

Comando:

```text
cargo tree -p architecture-transport-grpc --depth 1 -e normal
```

Esperado: las crates del workspace que aparecen son `architecture-application` y
`architecture-domain`; no aparecen `architecture-models` (arista retirada el 2026-12-09, issue #40,
Q1), `architecture-infrastructure` ni `tauri`. Las dos aristas que quedan bajan de capa.

Ejecutado (exit 0, 2026-12-09):

```text
architecture-transport-grpc v0.1.0 (crates/architecture-transport-grpc)
├── architecture-application v0.1.0 (crates/architecture-application)
├── architecture-domain v0.1.0 (crates/architecture-domain)
├── getrandom v0.3.4
├── http v1.6.0
├── prost v0.14.6
├── prost-types v0.14.6
├── tokio v1.54.1
├── tokio-stream v0.1.19
├── tonic v0.14.9
├── tonic-prost v0.14.9
├── tonic-web v0.14.9
├── tower v0.5.3
└── tower-http v0.7.1
```

### G7 · La capa 3 enlaza cinco crates del workspace — `architecture-ide`

Comando:

```text
cargo tree -p architecture-ide --depth 1 -e normal
```

Esperado: cinco crates del workspace —`architecture-application`, `architecture-domain`,
`architecture-infrastructure`, `architecture-models`, `architecture-transport-grpc`— y `tauri`.
`architecture-ir` no aparece: llega transitivamente a través de `architecture-infrastructure`.

Ejecutado (exit 0):

```text
architecture-ide v0.1.0 (apps/desktop/src-tauri)
├── architecture-application v0.1.0 (crates/architecture-application)
├── architecture-domain v0.1.0 (crates/architecture-domain)
├── architecture-infrastructure v0.1.0 (crates/architecture-infrastructure)
├── architecture-models v0.1.0 (crates/architecture-models)
├── architecture-transport-grpc v0.1.0 (crates/architecture-transport-grpc)
├── serde v1.0.229
├── serde_json v1.0.154
└── tauri v2.13.0
```

### G8 · Ninguna capa inferior enlaza la capa 3 — árbol inverso del anfitrión

Comando:

```text
cargo tree -i architecture-ide -e normal
```

Esperado: sólo la propia crate. Ningún crate del workspace la nombra.

Ejecutado (exit 0):

```text
architecture-ide v0.1.0 (apps/desktop/src-tauri)
```

### G9 · La capa 2 sólo es consumida por la capa 2 y la capa 3

Comando:

```text
for p in architecture-models architecture-transport-grpc; do cargo tree -i "$p" -e normal; done
```

Esperado: el único dependiente de `architecture-models` y de `architecture-transport-grpc` es
`architecture-ide` (capa 3). Ninguna crate de la capa 0 ni de la capa 1 aparece, y la capa 2 tampoco
se nombra a sí misma.

Ejecutado (exit 0, 2026-12-09):

```text
architecture-models v0.1.0 (crates/architecture-models)
└── architecture-ide v0.1.0 (apps/desktop/src-tauri)
architecture-transport-grpc v0.1.0 (crates/architecture-transport-grpc)
└── architecture-ide v0.1.0 (apps/desktop/src-tauri)
```

### G10 · Cada crate aparece en exactamente una fila de la tabla de §2

Comando:

```text
for c in architecture-domain architecture-ir architecture-application architecture-infrastructure architecture-models architecture-transport-grpc architecture-ide; do printf '%s ' "$c"; grep -cE "^\| [0-3] \| \`$c\` " docs/LAYERS.md; done
```

Esperado: `1` para cada crate. La expresión está anclada a la celda del crate, no a la fila
completa, para que una mención en la columna de razón o de evidencia no cuente como una segunda
fila. Un `0` es una crate sin capa; un `2` es una crate en dos capas.

Ejecutado (exit 0):

```text
architecture-domain 1
architecture-ir 1
architecture-application 1
architecture-infrastructure 1
architecture-models 1
architecture-transport-grpc 1
architecture-ide 1
```

El gate sólo conoce las crates de su lista: si `ls crates` devuelve un nombre que no está en ella, el
gate no lo ve. Agregar la crate nueva a la lista del gate es parte del mismo cambio que le da fila.

## 5. Cómo se ve una violación

Un revisor reconoce una violación por la arista, no por el diagrama. Las formas concretas:

- **Una línea `path` hacia arriba.** Un crate de capa N declara en su manifiesto un crate de capa
  mayor que N: `architecture-models` declarando `architecture-application`, o
  `architecture-application` volviendo a declarar `architecture-models`. El síntoma es una línea
  `architecture-X = { path = "../architecture-X" }` en el bloque `[dependencies]` de un crate que no
  debería verla.
- **Una arista de desarrollo.** Un `[dev-dependencies]` hacia una capa superior es una violación
  aunque `cargo tree -e normal` no la muestre. Se detecta leyendo el manifiesto o con `--edges dev`,
  no con los gates de §4.
- **Una crate sin fila.** Una crate nueva bajo `crates/` no aparece en la tabla de §2; el workspace
  la compila igual porque `Cargo.toml` declara `members = ["crates/*", ...]`. El síntoma es que
  `ls crates` tiene un nombre que ninguna fila mapea y que ningún gate de §4 mira.
- **Una importación que esquiva la arista.** Un `pub use` en una crate intermedia que reexporta una
  capa superior, o un `use architecture_transport_grpc::...` dentro de `architecture-application`:
  el código no compila sin la arista, pero la reexportación puede esconderla de una revisión que sólo
  lee manifiestos.
- **Una capa 0 con dependencias.** `architecture-domain` ganando `blake3`, `hex`, `chrono`,
  `serde_json` o cualquier crate del workspace. La única excepción registrada es `serde` con
  `derive` (DR-004, DR-005).
- **Una arista declarada y no usada que se defiende como "no pasa nada".** Cuenta como arista: si no
  tiene consumidor, se retira con una razón registrada (L19/L20, R16 en RFC-001), no se deja "por si
  acaso".
- **Un comentario que declara una arista que el manifiesto no tiene.** El manifiesto manda para la
  compilación, pero el comentario desinforma al revisor. Caso medido hoy:
  `crates/architecture-application/src/lib.rs:7-8@sha256:900763f2efa0d7a4` dice "`architecture-domain` y
  `architecture-models` only", y el manifiesto declara `architecture-domain` solo
  (`crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe`). Ver Q2.
- **Un gate verde que no prueba la regla.** `cargo tree --depth 1` no ve aristas de desarrollo ni
  aristas transitivas: un gate verde con un `[dev-dependencies]` hacia arriba sigue siendo una
  violación.

## 6. Lo que este documento no decide

- **La arquitectura interna del frontend.** S4 dice que la app puede tener su propia arquitectura por
  capas. Qué superficie usa la UI —el cliente gRPC generado o los comandos Tauri—, cómo se organiza
  `src/` y qué hace el webview con el endpoint que el anfitrión publica son decisiones de la capa 3,
  no de este documento.
- **Ninguna tabla de aristas existente.** ADR-031, RFC-001 §6.2 y
  `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 siguen siendo los dueños de las aristas de compilación.
  Este documento aporta el vocabulario de capas y la regla de dirección; si una de esas tablas
  permite algo que la regla prohíbe, se registra acá como pregunta abierta y se resuelve en el
  documento dueño, no por edición silenciosa.
- **Ningún refactor.** El mapa no mueve código. Si revela trabajo, queda como pregunta abierta y
  termina ahí.

### Preguntas abiertas

- **Q1 — resuelta el 2026-12-09 (issue #40): la arista se retiró.**
  `crates/architecture-transport-grpc/Cargo.toml` declaraba la arista a `architecture-models`;
  ningún `use architecture_models` la ejercía, y las menciones del crate eran comentarios
  (`crates/architecture-transport-grpc/src/lib.rs:9@sha256:b3728525bc33056f`,
  `crates/architecture-transport-grpc/src/conversion/mod.rs:16@sha256:c4bba150d3f661ce`) más la de
  `crates/architecture-transport-grpc/src/conversion/indexing.rs:238@sha256:50f53ec06802392d`. RFC-001 §6.2 ya la registraba
  como declarada sin uso. Se retiró en vez de darle un consumidor: los DTOs son el vocabulario del
  consumidor que el anfitrión sirve, y la conversión va de protobuf al dominio sin pasar por ellos.
  G6 y G9 se re-corrieron sin la arista (§4); ADR-031 y `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3
  registran el retiro con fecha.
- **Q2 — Un comentario de `architecture-application` declara una arista que el manifiesto no tiene.**
  `crates/architecture-application/src/lib.rs:7-8@sha256:900763f2efa0d7a4` dice que la dirección permitida es
  "`architecture-domain` y `architecture-models` only", mientras
  `crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` declara `architecture-domain` solo. Bajo la regla de
  §3, `models` está en la capa 2 y `application` en la 1: esa arista sería 1 → 2 y no está permitida.
  ADR-031 todavía la lista como dependencia admisible para `architecture-application`, así que la
  discrepancia es entre el comentario y la tabla del ADR, por un lado, y el manifiesto y esta regla,
  por el otro. Hoy el árbol cumple (G3). Corregir el comentario y ajustar la fila de ADR-031 en su
  propio documento es trabajo fuera de este; este documento sólo deja constancia.

## 7. Cómo se cita y cómo se mantiene

- Para decir en qué capa vive una crate, citar `docs/LAYERS.md` §2. Para decir qué arista está
  permitida, citar el documento dueño de la arista: ADR-031, RFC-001 §6.2 o
  `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3. Nunca las dos cosas a la vez: una tabla duplicada es una
  tabla que va a divergir.
- Un cambio de capa —mover una crate, agregar una, retirar una arista— se hace en el mismo PR que
  actualiza la tabla de §2, el gate de §4 que corresponda, la tabla dueña de la arista y el mapa de
  agentes (`AGENTS.md` §4). Un gate que falla es una arista real, no un documento
  desactualizado.
- Los cuatro textos de §1 son del owner. Se citan literalmente; no se parafrasean ni se corrigen las
  tildes.
