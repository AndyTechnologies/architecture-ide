# Definition of Done

Una tarea termina solo si:

- [ ] Cambia un comportamiento o contrato requerido (no solo la documentación cuando se prometía funcionalidad).
- [ ] Respeta las decisiones aprobadas y muestra explícitamente las pendientes.
- [ ] Reutiliza funciones upstream y evita duplicar infraestructuras.
- [ ] No introduce una dependencia, esquema, contrato público o refactor mayor sin aprobación.
- [ ] El dominio no importa GPUI, protobuf ni detalles físicos de CodeGraph.
- [ ] Errores y estados parciales se representan explícitamente.
- [ ] Tests relacionados ejecutados; los no ejecutados se informan sin maquillarlos.
- [ ] `cargo fmt`, clippy y pruebas reales en el fork Rust cuando corresponda.
- [ ] Seguridad, trust y permisos no se degradan.
- [ ] El cambio deja el repositorio legible, con docs ajustadas si hay contrato modificado.
- [ ] Entrega final breve: hechos, decisiones, tests, límites, siguiente acción.
