# Arquitectura IDE — Guía visual del motor de indexación

Estado descrito: el motor de indexación tal como lo construye la cadena de PRs del issue #63
(11 de diciembre de 2026). Guía explicativa, no RFC normativo: ante cualquier duda, mandan
`docs/rfc/RFC-003-parsing-and-language-frontends.md` y `docs/rfc/RFC-002-canonical-ir.md` §8.

## 1. Arquitectura general

El motor recorre un proyecto, identifica sus archivos, analiza el código y extrae información
arquitectónica. Todavía no ensambla ni persiste el grafo definitivo.

```mermaid
flowchart TD
 A["Frontend: pulsar Indexar"] --> B["Host Tauri / Rust"]
 B --> C["Puerto SessionCoordinator"]
 C --> D["IndexingCoordinator"]
 D --> E["Walker"]
 D --> F["Hashing"]
 D --> G["Registry"]
 G --> H["LanguageFrontend / Tree-sitter"]
 E --> I["Snapshot + Facts"]
 F --> I
 H --> I
 I -.-> J["Ensamblador y persistencia (pendiente)"]
```

El coordinador es el director de orquesta: delega el recorrido, la identificación y el análisis.
El host confirma la petición al frontend, inicia una sesión en segundo plano y llama a
`run_indexing(session_id)`.

## 2. Primera pasada: descubrir el proyecto

```text
mi-proyecto/
├── src/
│   ├── main.rs
│   ├── user.rs
│   └── service.rs
├── target/       (ignorado en este ejemplo)
├── Cargo.toml
├── README.md
└── logo.png
```

```mermaid
flowchart TD
 W["Walker: discover_and_classify"] --> S["Código fuente: .rs"]
 W --> M["Manifiesto: Cargo.toml"]
 W --> O["Otro: README.md"]
 W --> B["Binario: logo.png"]
 W --> R["Diagnósticos y clasificaciones especiales"]
```

El Walker recorre carpetas con las reglas de exclusión y devuelve `DiscoveryResult`, con archivos
clasificados y diagnósticos. Cada `ClassifiedFile` contiene ruta, ruta relativa, clasificación,
tamaño y motivo. El coordinador convierte las clasificaciones especiales pertinentes en
advertencias. Aquí todavía no se analiza el código.

## 3. Hashing e identificación

```mermaid
flowchart TD
 A["main.rs"] --> H1["BLAKE3: a81f29c..."]
 B["user.rs"] --> H2["BLAKE3: b93d17e..."]
 C["service.rs"] --> H3["BLAKE3: c72a45b..."]
 H1 --> I["Inventario ordenado de SnapshotFileEntry"]
 H2 --> I
 H3 --> I
 I --> S["SnapshotId"]
 K["Configuración, esquema y versiones de adaptadores"] --> S
 S --> F["FactScope: workspace + snapshot"]
```

El hash identifica el contenido; el SnapshotId identifica el estado del proyecto y su configuración
de análisis. Los hashes mostrados son ilustrativos.

| Simulación | Antes | Después de añadir email a User |
|---|---|---|
| Hash de user.rs | b93d17e... | f72c98a... |
| SnapshotId | 8f2b91d... | 9d4c71e... |

Esto permite diseñar indexación incremental en el futuro; no significa que ya exista. Actualmente
la pasada 2 relee los archivos reclamados, pues el hashing descarta el contenido.

## 4. Segunda pasada: seleccionar el parser

```mermaid
flowchart TD
 A["Archivo fuente"] --> R["FrontendRegistry: select"]
 R -->|".rs"| B["RustFrontend"]
 R -->|".ts"| C["TypeScriptFrontend"]
 R -->|".tsx / .js / .jsx"| D["Sin frontend: unclaimed"]
 B --> T["Tree-sitter"]
 C --> T
 T --> E["Extracted: facts + parse"]
```

El registry selecciona por las extensiones declaradas. El coordinador lee el texto solo si existe un
frontend que reclame el archivo. El frontend recibe `SourceInput` y `ScopeKeys`. Para añadir Python,
por ejemplo, se implementaría y registraría otro frontend sin cambiar el contrato del coordinador.

## 5. ¿Qué hace Tree-sitter?

```rust
mod users {
    struct User {
        id: u32,
        name: String,
    }

    impl User {
        fn save(&self) {
            database::insert(self);
        }
    }
}
```

```mermaid
flowchart TD
 A["source_file"] --> B["mod_item: users"]
 B --> C["struct_item: User"]
 B --> D["impl_item: User"]
 C --> E["field_declaration: id"]
 C --> F["field_declaration: name"]
 D --> G["function_item: save"]
 G --> H["call_expression: database::insert"]
```

Árbol sintáctico simplificado: se omiten nodos intermedios. Tree-sitter reconoce la sintaxis; el
frontend interpreta qué importancia arquitectónica tiene cada nodo. No construye por sí solo el
grafo arquitectónico.

## 6. Recursividad del parser

La función `walk` recorre el árbol y conserva el contenedor actual. El contenedor cambia al entrar
en un módulo o struct; los métodos de un `impl` se asocian al tipo, no al módulo.

```mermaid
flowchart TD
 A["walk: archivo"] --> B["users: nuevo contenedor"]
 B --> C["User: nuevo contenedor"]
 C --> D["id: campo de User"]
 C --> E["name: campo de User"]
 B --> F["impl User"]
 F --> G["save: método asociado a User"]
```

| Paso | Nodo | Contenedor al entrar | Resultado |
|---|---|---|---|
| 1 | Archivo | Ninguno | Inicia recorrido |
| 2 | users | Archivo | Entidad módulo |
| 3 | User | users | Símbolo struct |
| 4 | id | User | Símbolo campo |
| 5 | name | User | Símbolo campo |
| 6 | save | Tipo User | Símbolo función |

La clave de un símbolo incluye su tipo, contenedor y nombre. Un extremo que la sintaxis no puede
resolver puede quedar como camino sin tag; no se inventa su identidad definitiva.

## 7. ¿Qué son los Facts?

Un hecho de símbolo describe algo que existe (struct, campo, función); un hecho de entidad puede
describir un módulo; un hecho de relación describe cómo se conectan. La evidencia registra de dónde
se extrajo la información.

```mermaid
flowchart TD
 U["Entidad: users"] -->|Declares| S["Struct: User"]
 S -->|Declares| I["Field: id"]
 S -->|Declares| N["Field: name"]
 S -.-> F["Function: save (asociación conceptual)"]
```

Este grafo es conceptual: no presupone que los extremos sin resolver tengan ya una identidad
canónica. Los cuatro kinds emitibles son `Contains`, `Declares`, `Implements` e `Imports`. Las
llamadas y construcciones se registran como referencias no resueltas, no como relaciones `Calls` o
`Creates`. Los imports de paquetes requieren información de paquetes que todavía no llega al
frontend.

El coordinador inserta los hechos en un `FactSet`, fusionando evidencia para identidades repetidas;
un conflicto de modo se reporta como advertencia.

## 8. ¿Qué pasa si el código tiene errores?

```mermaid
flowchart TD
 A["Tree-sitter parse"] --> B{"Resultado"}
 B --> C["Complete: análisis completo"]
 B --> D["Partial: conserva hechos sanos y rangos de error"]
 B --> E["Failed: análisis fallido"]
 E --> F["Warning ParserError"]
 C --> G["Continuar con otros archivos"]
 D --> G
 F --> G
```

El parser no aborta todo el proyecto por una llave olvidada. Omite subárboles problemáticos y
conserva lo que puede interpretar.

## 9. Estado y trabajo pendiente

| Componente | Estado |
|---|---|
| Walker | Implementado |
| Hashing | Implementado |
| SnapshotId | Implementado |
| Registry de frontends | Implementado en la cadena del issue #63 |
| Tree-sitter Rust y TypeScript | Implementado en la cadena del issue #63 |
| Extracción de hechos y tipos de símbolo | Implementado en la cadena del issue #63 |
| `SourceExtraction` en RAM | Implementado en la cadena del issue #63 |
| Ensamblador IR-9 | Pendiente |
| Persistencia de hechos | Pendiente |

El coordinador crea y verifica `SourceSnapshot`, completa la sesión y conserva
`SourceExtraction { facts, parses, unclaimed }` en memoria. La persistencia requiere el ensamblador
y la enmienda de RFC-002 para la sección de parseo (`DR-LF-02`).

```mermaid
flowchart LR
 A["user.rs: User.save"] -.-> B["database.rs: insert (Calls, pendiente de resolución)"]
```

## 10. Propuesta de evolución

```mermaid
flowchart TD
 A["Walker: qué archivos existen"] --> B["Parser: qué contiene cada archivo"]
 B --> C["Facts: entidades y relaciones detectadas"]
 C -.-> D["Resolver: a qué entidad apunta cada referencia"]
 D -.-> E["Assembler: representación arquitectónica"]
 E -.-> F["Persistence: guardar resultado"]
 F -.-> G["Visualization: mostrar grafo"]
```

Mantener el resolver separado del parser: resolver una referencia puede requerir información de
otros archivos. El orden exacto entre ensamblaje y resolución es una propuesta de diseño, no un
contrato aprobado.

En resumen: ya existe el motor que descubre y lee las piezas del código; falta conectar esas piezas
para entender la arquitectura completa. Las decisiones que este documento describe están en
`odd/tasks/source-parser.md` (specs S1–S8, tareas T1–T6, y el registro L1–L14 de cada corrección).
