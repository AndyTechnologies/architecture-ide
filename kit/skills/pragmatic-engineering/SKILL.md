---
name: pragmatic-engineering
summary: Reglas adaptadas del enfoque pragmatic-engineering del usuario para Rust, GPUI, TypeScript y agentes.
---

# Pragmatic Engineering — Adaptación para Architecture IDE

Fuente de preferencias: https://github.com/pazos-dev/pragmatic-engineering. Este archivo es una adaptación contextual, no una copia automática del repositorio.

1. Inspecciona código, convenciones, contratos, fixtures, tests y código reutilizable antes de editar.
2. Identifica invariantes y menor solución completa. Evita sobreingeniería, abstracciones vacías, duplicados y capas que no aportan valor.
3. Dominios complejos pueden separar core/application/infrastructure; no forzar esa estructura en cada crate.
4. CQRS lógico cuando sirva (comandos/consultas separados semánticamente), no dos BD o event sourcing innecesarios.
5. Rust: ownership explícito, `Result` y errores tipados en fronteras, `snake_case`, módulos por responsabilidad, tests `#[cfg(test)]`; no replicar getters/`default export` de TS.
6. TypeScript donde exista realmente (herramientas complementarias): tipos estrictos, funciones cohesionadas, archivos camelCase, comillas dobles y punto y coma según contexto.
7. Guards/reglas: extraer condicionales solo cuando representen políticas/invariantes compartidas. Guard clauses para fallos tempranos.
8. DI por parámetros o constructor cuando haya dependencias reales. Evitar configuraciones globales mutables.
9. No añadir dependencias externas, cambiar API pública/esquema, hacer refactor mayor ni variar arquitectura sin aprobación.
10. Preferir pruebas con implementaciones reales y fixtures aislados; tests en español para nuevos casos. Correr los afectados y reportar qué quedó sin ejecutar.
11. Archivos cohesionados, evitar fragmentación; revisar archivos ~300 líneas; justificar más de ~500 según complejidad.
12. Documentar decisiones, no obviedades. Hacer ajustes pequeños relacionados si son reversibles; no desviar el alcance.
13. Reporte breve final: qué, por qué, pruebas y riesgos.

Para necesidades detalladas, consultar el repositorio upstream de la skill y su referencia `guards-and-rules`.
