# Cómo funciona — el flujo completo, explicado desde cero

Este documento cuenta **qué hace el producto y cómo lo hace, en orden**. Está escrito para
alguien que llega al repositorio sin contexto: no asume que sepas qué es un grafo canónico ni por qué
hay siete crates.

**Lo que este documento no es:** no manda. No decide contratos ni aristas. Explica; la autoridad vive
en `proto/architecture/v1/` (el contrato), `docs/rfc/` y `docs/bible/decisions/` (las decisiones), y
`docs/LAYERS.md` (qué crate vive en qué capa y qué puede depender de qué). Si algo de acá contradice a
esos documentos, ganan ellos y este archivo tiene un bug.

---

## 1. Qué es esto, en dos párrafos

Un proyecto de software es un montón de archivos con una estructura que nadie tiene entera en la
cabeza. `architecture-ide` **lee esos archivos, deriva la estructura que hay adentro y la guarda en un
grafo** para que puedas verla y recorrerla. Lo que produce no es una sugerencia: cada hecho está
atado a los bytes exactos del archivo del que salió, de modo que el mismo código siempre da el mismo
resultado.

**El producto es el motor, no el editor.** El motor es local, está escrito en Rust, no usa modelos de
lenguaje ni servicios externos, y expone lo que sabe por un contrato gRPC. La interfaz de hoy es una
app de Tauri, pero podría ser otra cosa —un fork de Zed, una extensión, un CLI— sin tocar el motor.
Esa es toda la apuesta del proyecto: **una interfaz es reemplazable, la evidencia no**.

### Glosario mínimo

| Palabra | Qué significa acá |
|---|---|
| **Workspace** | La carpeta raíz que abriste. Un workspace tiene proyectos adentro. |
| **Proyecto** | Unidad reconocible dentro del workspace: un `Cargo.toml`, un `package.json`. |
| **Paquete** | La unidad de distribución de un proyecto, con sus dependencias. |
| **Sesión de indexación** | Una corrida que recorre el workspace y produce un snapshot. Se puede cancelar y reintentar. |
| **Snapshot** | La foto verificada del workspace en un momento: qué archivos, con qué hash, con qué identidad. |
| **Identidad** | El nombre estable de una cosa, derivado de su contenido. Dos cosas iguales tienen la misma identidad; una que cambió, no. |
| **Grafo** | Los nodos y las aristas que salen de la evidencia: archivos, módulos, símbolos y cómo se relacionan. |

---

## 2. Las piezas y quién hace qué

Siete crates, cada uno con un trabajo. La regla es una sola: **nadie de abajo puede mirar hacia
arriba**. El dominio no sabe que existe un transporte; el transporte no sabe que existe una interfaz.

```mermaid
flowchart TB
    subgraph L3["Capa 3 · lo que ves"]
        UI["WebView React<br/>la interfaz de hoy"]
        HOST["anfitrión Tauri<br/>arranca el servidor y publica endpoint<br/>y token en la webview, que no los lee"]
    end

    subgraph L2["Capa 2 · cómo sale el motor"]
        TR["architecture-transport-grpc<br/>servidor gRPC en el mismo proceso"]
        MODELS["architecture-models<br/>formas de la frontera"]
    end

    subgraph L1["Capa 1 · el motor"]
        APP["architecture-application<br/>casos de uso y puertos"]
        INFRA["architecture-infrastructure<br/>lo que toca el disco"]
    end

    subgraph L0["Capa 0 · la verdad"]
        DOMAIN["architecture-domain<br/>tipos y reglas del negocio"]
        IR["architecture-ir<br/>identidad derivada del contenido"]
    end

    UI -->|"12 comandos de negocio registrados,<br/>sin un solo llamador · objetivo: gRPC-Web"| HOST
    HOST -->|"arranca"| TR
    HOST -->|"cablea los adaptadores"| INFRA
    TR -->|"traduce cada operación a un caso de uso"| APP
    TR -->|"declarada, sin consumidor de código hoy"| MODELS
    TR -->|"nombra tipos del dominio"| DOMAIN
    MODELS -->|"envuelve tipos"| DOMAIN
    INFRA -->|"implementa los puertos"| APP
    INFRA -->|"usa el modelo"| DOMAIN
    INFRA -->|"deriva identidades"| IR
    APP -->|"usa los tipos"| DOMAIN
```

La pieza que más confunde y conviene decir: **el anfitrión sí enlaza el transporte**, porque aloja el
servidor en el mismo proceso; el **WebView no enlaza nada**, habla por el cable. Por eso la interfaz
es reemplazable y el motor no se entera.

---

## 3. El flujo, paso a paso

Todo lo que pasa se dispara con dos operaciones del contrato: **abrir un workspace** y **arrancar una
indexación**. Son dos tiempos distintos, y esa separación es deliberada: abrir es barato, indexar es
caro.

**Quién aprieta el botón.** Lo que sigue es lo que hace el motor cuando alguien arranca el flujo. La
interfaz que aparece en el recorrido es la llamadora **prevista**, no la de hoy: hoy lo único que la
webview llama es el andamiaje de demo (`calculate_statistics`), y las operaciones de negocio se pueden
pedir por el contrato o por los comandos del anfitrión, pero ningún código del WebView las pide. Leé
el recorrido como el del motor; el estado de la conexión está en §5 y §6.

### 3.1 Abrir un workspace

1. El llamador pide `OpenWorkspace` con una ruta.
2. El caso de uso **valida y canonicaliza** la ruta: dos caminos distintos al mismo directorio tienen
   que dar el mismo workspace.
3. **Descubre qué hay adentro**: recorre buscando manifiestos y arma los proyectos y sus paquetes.
4. Registra el workspace en memoria y devuelve cuántos proyectos encontró.

Si volvés a abrir el mismo root, no vuelve a caminar el árbol: devuelve el que ya estaba. Reabrir
cuesta una resolución de ruta, no un recorrido.

### 3.2 Indexar: los seis pasos reales

Una sesión de indexación atraviesa exactamente estos seis pasos. **Tres de los seis publican un nombre
de etapa en el stream de progreso**: `Discovering` en el paso 2, `Hashing` en el paso 3 y `Verifying`
en el paso 5. Los otros tres ocurren dentro de la corrida sin un nombre propio: el paso 1 no publica
nada propio (corre entre dos anuncios de `Discovering`), el paso 4 se anuncia con el mensaje "Building
source snapshot" pero bajo el nombre `Verifying`, que ya existía, y el paso 6 se ve como el estado
final. El bus de sesión emite además `Pending` al crear la sesión, así que por el stream pasan cinco
nombres —`Pending`, `Discovering`, `Hashing`, `Verifying` y el final (`Completed`, o `Cancelled`/`Failed`
si la corrida no termina bien)— para seis pasos.

```mermaid
flowchart LR
    S1["1 · Preparar el filtro<br/>qué se ignora en este workspace"]
    S2["2 · Descubrir y clasificar<br/>qué archivos hay y de qué tipo"]
    S3["3 · Leer y hashear<br/>en paralelo, por lotes"]
    S4["4 · Construir el snapshot<br/>con la identidad del conjunto"]
    S5["5 · Verificar el snapshot<br/>volver a leer y comparar"]
    S6["6 · Cerrar la sesión<br/>de forma atómica"]

    S1 --> S2 --> S3 --> S4 --> S5 --> S6
```

El vocabulario de estados declara **once valores**, pero no todos existen en la práctica: `Parsing`,
`Extracting`, `Resolving` y `BuildingGraph` no los emite ningún código. Son nombres que quedaron
declarados para etapas que el pipeline hoy no tiene —no hay parseo de sintaxis ni resolución de imports
todavía—; si abrís el enum y no los ves pasar, el incompleto es el pipeline, no este documento. El
contrato los deja fuera del cable a propósito (RFC-002 G-07, "either implemented or absent") y los
mapea a `INDEXING_STATUS_UNSPECIFIED`.

**Paso 1 — Preparar el filtro.** Se arma la lista de lo que no se indexa: dependencias, artefactos de
build, basura del sistema. Es la primera decisión del run y afecta todo lo que viene después.

**Paso 2 — Descubrir y clasificar.** Se recorre el árbol y se decide, para cada archivo, si entra y de
qué tipo es. Los archivos que se descartan no se descartan en silencio: quedan como diagnóstico.

**Paso 3 — Leer y hashear.** Los archivos admitidos se procesan **en paralelo** y por lotes. De cada
uno se leen los bytes y se calcula su hash. El progreso se actualiza lote a lote, así que el stream
muestra algo mientras pasa, no al final.

**Paso 4 — Construir el snapshot.** Con todos los pares (archivo, hash) se arma el snapshot y se le
calcula su **identidad**: un identificador que cubre el manifiesto completo. Si un solo byte de un
solo archivo cambia, cambia el snapshot.

**Paso 5 — Verificar.** El paso que hace que esto sea un producto y no un script: **se vuelve a
recorrer y a hashear** para comprobar que el snapshot describe el disco tal como está. Si algo se movió
mientras corría, el snapshot no se publica. Un índice que miente es peor que no tener índice.

**Paso 6 — Cerrar.** La sesión pasa a completada con su identidad de snapshot, de forma atómica:
nadie puede observar una sesión terminada sin saber qué snapshot produjo. Si la cancelaste, termina
como cancelada, no como completada a medias.

### 3.3 Todo junto, con los actores

```mermaid
sequenceDiagram
    autonumber
    participant UI as Interfaz
    participant H as Anfitrión
    participant T as Servidor gRPC
    participant A as Casos de uso
    participant I as Infraestructura
    participant D as Disco

    UI->>H: abre el workspace
    H->>T: (lo arranca si no estaba)
    H->>A: OpenWorkspace(ruta)
    A->>I: validá y canonicalizá
    I->>D: resuelve la ruta
    A->>I: descubrí proyectos
    I->>D: recorre manifiestos
    I-->>A: proyectos y paquetes
    A-->>UI: workspace abierto, N proyectos

    UI->>A: StartIndexing(workspace)
    A->>I: corré la sesión
    I->>D: 1 y 2 · filtrar, recorrer, clasificar
    I->>D: 3 · leer y hashear en paralelo
    I-->>UI: eventos de progreso (stream)
    I->>I: 4 · construir snapshot
    I->>D: 5 · releer y verificar
    I-->>A: sesión completada + identidad
    A-->>UI: listo, snapshot X
```

La interfaz puede **mirar la corrida mientras pasa**: hay una operación de streaming que emite el
estado a medida que avanza —cinco nombres de estado para seis pasos, como dice §3.2, más los deltas de
progreso lote a lote—. No hace falta sondear.

---

## 4. El corazón: de bytes a identidad

Esto es lo que hace que el proyecto sea determinista, y es la parte que conviene entender bien.

```mermaid
flowchart LR
    B["los bytes exactos<br/>del archivo"] --> H["hash BLAKE3<br/>del contenido"]
    H --> ID["identidad canónica<br/>nodo · arista · snapshot · warning"]
    ID --> W["se envuelve en el tipo<br/>del dominio (opaco)"]
    W --> G["nodos y aristas<br/>del grafo"]
    G --> S["snapshot<br/>verificado"]
```

Tres reglas que salen de ahí, y ninguna es un detalle de estilo:

- **Nada se adivina.** El hecho se deriva de los bytes del archivo, no de lo que parece que es.
- **El orden no depende del azar.** Las colecciones que importan son ordenadas (`BTreeMap`), nunca
  hash maps: el mismo código produce los mismos nodos en el mismo orden.
- **La identidad se calcula aparte, a propósito.** El dominio no carga la librería de hashing; la
  identidad vive en su propia crate para que el dominio pueda seguir siendo puro.

Por eso dos corridas sobre el mismo código dan el mismo resultado, y por eso el resultado se puede
comparar, versionar y citar.

---

## 5. Cómo sale del motor

El motor no le habla a la interfaz: le habla al contrato. Hay tres servicios y once operaciones.

| Servicio | Operaciones | Para qué |
|---|---|---|
| **WorkspaceService** | abrir, cerrar, listar | manejar qué carpetas están abiertas |
| **IndexingService** | arrancar, consultar, listar, cancelar, reintentar, **observar** | correr el trabajo caro y verlo en vivo |
| **ConfigService** | leer, actualizar | la configuración del proyecto y la del usuario |

El contrato vive en `proto/architecture/v1/` y es la **única fuente**: el código de Rust se genera al
compilar, el de TypeScript se regenera con un comando y se commitea. Nadie edita lo generado a mano.

```mermaid
flowchart LR
    UI["Interfaz"] -->|"12 comandos de negocio registrados<br/>sin un solo llamador"| H["Anfitrión"]
    UI -.->|"objetivo: gRPC-Web<br/>por loopback con token"| T["Servidor gRPC"]
    H --> T
    T --> APP["Casos de uso"]

    classDef target stroke-dasharray: 5 5
    class UI target
```

Hoy la UI **no** resuelve el negocio: el anfitrión registra los doce comandos de negocio y **ningún
llamador los usa**. El único tráfico que la webview genera es la demo de estadísticas
(`calculate_statistics`), que es andamiaje y no negocio. Los doce comandos existen como camino
—están cableados y compilan—, pero es un camino que hoy no lleva nada: la interfaz consume una demo,
no el producto. El servidor gRPC ya existe al lado y el cliente gRPC-Web ya está generado y
commiteado. Lo que falta es el paso que une la interfaz con el contrato —y después apagar los
comandos—, que es lo que convierte "un motor con una app" en "un motor con una interfaz
reemplazable".

---

## 6. Qué está y qué falta

Ser explícito con esto es parte del producto. Hoy:

| Pieza | Estado |
|---|---|
| Abrir workspaces y descubrir proyectos y paquetes | funciona |
| Indexar: filtrar, clasificar, hashear, snapshot, verificar | funciona |
| Identidad canónica derivada del contenido | funciona |
| Contrato gRPC con sus tres servicios y el stream de progreso | funciona |
| Configuración por proyecto y por usuario | funciona |
| Servidor local con token y loopback | funciona |
| **Grafo poblado y proyecciones** | **falta**: las consultas de grafo responden "no implementado" |
| **Persistencia del grafo entre sesiones** | **falta**: hoy se reindexa |
| **La UI consumiendo el contrato** | **falta**: no lo consume, y tampoco hace operaciones de negocio por IPC: la webview hace una sola llamada, `calculate_statistics`, que es andamiaje de demo, y ninguno de los doce comandos de negocio tiene llamador |
| **Integración continua** | **falta**: ningún gate corre solo |

La primera de las que faltan es la que cambia la categoría del producto: sin grafo poblado hay
inventario de archivos, no arquitectura.

---

## 7. Cómo comprobarlo vos mismo

Desde la raíz del repositorio. No hace falta creerle a este documento:

```bash
# 1. El contrato y sus operaciones
grep -c "  rpc " proto/architecture/v1/*.proto

# 2. El motor no depende de la interfaz: esto FALLA, y el error es la prueba
cargo tree -p architecture-domain -i tauri

# 3. Cada capa respeta su borde
cargo tree -p architecture-application --depth 1 -e normal
cargo tree -p architecture-transport-grpc --depth 1 -e normal

# 4. Los tests del motor
cargo test -p architecture-domain -p architecture-ir -p architecture-models
```

El paso 2 es el que más se lee mal: `cargo tree` **no sale vacío, falla** con
`package ID specification 'tauri' did not match any packages`. Ese exit code es la prueba de que el
dominio no depende de Tauri.

---

## 8. Dónde seguir

- **Qué crate vive en qué capa y qué puede depender de qué:** `docs/LAYERS.md`.
- **Por qué el producto es el motor:** `docs/PRODUCT_BOUNDARY.md`.
- **Qué está implementado y qué no:** la tabla de la sección 6 de este documento y los issues abiertos de
  la serie MVP.
- **Las decisiones y su porqué:** `docs/bible/decisions/` y `docs/bible/DECISIONS.md`.
- **El contrato:** `proto/architecture/v1/` y `proto/README.md`.
- **Qué le falta al MVP:** los issues abiertos de la serie MVP.

Si encontrás algo en este documento que no coincide con el código, **gana el código**: abrí un issue
con el comando que lo muestra.
