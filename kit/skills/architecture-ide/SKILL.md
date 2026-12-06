---
name: architecture-ide
summary: Implementa Architecture IDE sobre forks de Zed/CodeGraph e integra agentes Gentle Shell de forma pragmática, segura y verificable.
---

# Architecture IDE — Skill de proyecto

## Contexto obligatorio

1. Leer `docs/PROJECT_BIBLE.md` y `docs/DECISIONS.md` antes de alterar arquitectura.
2. Leer `docs/CODEGRAPH_INTEGRATION.md`, `docs/DOMAIN_MODEL.md`, `docs/API_AND_CONTRACTS.md` para trabajar en engine.
3. Leer `docs/DIAGRAMS_AND_LAYOUTS.md` al trabajar con GPUI.
4. Leer `docs/AGENTS_AND_CONTEXT.md` y `docs/SECURITY.md` para MCP/ACP/Gentle Shell.
5. Cumplir la skill `skills/pragmatic-engineering/SKILL.md`.

## Flujo de trabajo

- Inspeccionar la implementación y tests upstream, identificar qué existe y qué falta.
- Explicar el cambio más pequeño que cumple el objetivo, sus invariantes y alternativas solo si realmente afectan a la decisión.
- No mezclar cambios de editor, motor y agente en un mismo PR si se pueden verificar independientemente.
- Mantener contratos explícitos entre motor gRPC y renderer GPUI, sin tipos de GPUI en dominio.
- Consultas/código con procedencia, snapshot y restricciones de tamaño.
- Para parsing, usar CodeGraph antes de desarrollar un parser propio.
- Para agentes, reutilizar Gentle Shell/RPC/Engram y las herramientas CodeGraph antes de añadir orquestación o memoria.
- Verificar con pruebas reales; informar resultados y fallos.

## Antipatrones prohibidos

- Reimplementar CodeGraph en paralelo sin pruebas de necesidad.
- Guardar dos grafos idénticos por defecto.
- Crear cientos de nodos GPUI sin culling ni perf tests.
- Ejecutar un refactor renombrando texto indiscriminadamente.
- Completar silenciosamente una decisión pendiente.
- Afirmar precisión de CFG, dataflow o Big-O cuando no hay evidencia.
- Introducir MCP de escritura en el motor sin diseño/autorización.

## Entrega

Una tarea pequeña entrega diff y tests. Una fase entrega una demo vertical de extremo a extremo, benchmark/criterios relevantes, ADR si cambia contrato, guía y resumen.
