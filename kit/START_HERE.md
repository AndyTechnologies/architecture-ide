# Inicio rápido — Architecture IDE

## 1. Extraer y revisar

```bash
unzip Architecture-IDE-Project-Kit.zip
cd Architecture-IDE-Project-Kit
python3 scripts/validate_kit.py
```

## 2. Obtener las fuentes reales (voluntario)

```bash
./scripts/bootstrap.sh --clone
```

Esto clona copias locales de Zed y CodeGraph en `upstreams/`, **no crea forks de GitHub**, no altera los repositorios originales y no instala dependencias del sistema. Son repositorios grandes y pueden necesitar una buena conexión.

Para trabajar en forks de GitHub propios, crearlos desde la interfaz GitHub y pasar las URLs al script:

```bash
ZED_REPO=https://github.com/TU_ORG/zed.git \
CODEGRAPH_REPO=https://github.com/TU_ORG/CodeGraph.git \
./scripts/bootstrap.sh --clone
```

## 3. Probar el esqueleto Rust

```bash
cargo test --manifest-path starter/architecture-core/Cargo.toml
cargo run --manifest-path starter/architecture-core/Cargo.toml --example small_graph
```

Requiere Rust instalado; no utiliza CodeGraph ni dependencias de terceros. Esto valida el modelo de ejemplo, **no** la compilación de Zed o CodeGraph.

## 4. Entregar la primera tarea a Gentle Shell / agente

Abrir este directorio como workspace y proporcionar el archivo `agents/prompts/00-inicio.md`. El agente deberá leer `AGENTS.md`, `docs/DECISIONS.md`, `docs/ROADMAP.md`, `docs/CODEGRAPH_INTEGRATION.md` y la skill del proyecto antes de cambiar código.

Primera tarea real recomendada: crear los forks, fijar commits, compilar CodeGraph original sin modificaciones y publicar un inventario de crates y APIs de análisis. Después introducir la primera consulta de símbolos por gRPC en el mismo proceso del servidor.

## Estado (no confundir)

| Área | Estado |
|---|---|
| Biblia y decisiones | Documentadas en este ZIP |
| Ejemplo Rust mínimo | Incluido como código fuente; requiere ejecutar `cargo test` localmente |
| Contrato Protobuf | Borrador, sin generación de bindings |
| Fork de Zed | No creado todavía |
| Fork de CodeGraph | No creado todavía |
| gRPC real integrado | Pendiente |
| GPUI diagrama real | Pendiente |
| Gentle Shell RPC real dentro del fork Zed | Pendiente |
| Persistencia definitiva | Pendiente de decisión |

No declares completada una fase solamente porque sus documentos existan.
