# Persistencia — revisión D20 pendiente

## Confirmado

CodeGraph existente mantiene un grafo mutable en memoria y persiste índices/grafos mediante RocksDB. Nuestro IDE necesita guardar layouts manuales, preferencias y configuraciones locales, y ofrecer un contrato de snapshots con identidad lógica estable.

## Alternativas por decidir

**A (recomendada, NO aprobada):** RocksDB sigue siendo propiedad de CodeGraph; SQLite guarda preferencias visuales/configuración propia. No persistir un grafo duplicado. Generar proyecciones canónicas versionadas desde el grafo.

**B:** migrar el backend de almacenamiento de CodeGraph a SQLite para todo; mayor ruptura con upstream, requiere benchmarks y refactorización.

**C:** mantener dos copias completas del grafo en RocksDB y SQLite; descartada como recomendación por costo y riesgo, pero no prohibida por decisión formal.

## Reglas independientes de la elección

- Persistencia visual separada semánticamente de la evidencia del código.
- Si se usa RocksDB y SQLite, no prometer transacciones ACID cruzadas automáticamente. Versionar referencias; tolerar reconstrucción de preferencias con nodos huérfanos.
- Guardar solo snapshots verificados; usar metadatos de esquema/analizador y política de migración.
- Posiciones de nodos ancladas a ID lógico y al tipo de diagrama, con reconciliación tras rename.
- Cambios de buffer sin guardar viven en memoria de sesión, sin persistirse como archivo fuente.
- No borrar datos de CodeGraph ajenos a nuestro fork ni reutilizar su directorio global de producción sin política explícita.

## Propuesta inicial de tablas SQLite (NO migración aprobada)

```sql
CREATE TABLE diagram_layout (
  workspace_key TEXT NOT NULL,
  view_key TEXT NOT NULL,
  layout_profile TEXT NOT NULL,
  revision INTEGER NOT NULL,
  options_json TEXT NOT NULL,
  PRIMARY KEY (workspace_key, view_key, layout_profile)
);

CREATE TABLE pinned_node (
  workspace_key TEXT NOT NULL,
  view_key TEXT NOT NULL,
  layout_profile TEXT NOT NULL,
  symbol_id TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  PRIMARY KEY (workspace_key, view_key, layout_profile, symbol_id)
);
```

Esta DDL es ilustrativa. No aplicarla antes de aprobar D20 y precisar migraciones/versiones.
