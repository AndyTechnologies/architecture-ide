# architecture-core-starter

Crate Rust mínimo, **sin dependencias externas**, para ilustrar el modelo lógico de Architecture IDE. No reemplaza CodeGraph. Sirve para validar IDs deterministas, nodos/aristas con evidencia y publicación atómica de snapshots, sin incorporar gRPC antes de aprobación.

```bash
cargo test --manifest-path starter/architecture-core/Cargo.toml
cargo run --manifest-path starter/architecture-core/Cargo.toml --example small_graph
```

El layout incluido es un **grid didáctico**, no Sugiyama ni un renderer de diagramas de producción. No intentes copiar esta estructura de forma mecánica al fork antes de inspeccionar el código real de CodeGraph.

## Archivos

- `identity.rs` — ID lógico de componentes de longitud, resistente a colisiones de concatenación.
- `graph.rs` — grafo con relaciones confirmadas y evidencia.
- `snapshot.rs` — publicación por revisión con validación.
- `layout.rs` — layout grid determinista para prueba.
- `examples/small_graph.rs` — demostración de dos clases conectadas.

Requiere Rust local; las pruebas no se han ejecutado en el entorno de generación si no está instalado `cargo`.
