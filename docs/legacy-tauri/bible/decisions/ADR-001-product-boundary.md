# ADR-001 — Architecture-first product boundary

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `PROJECT_BIBLE.md`, `ROADMAP.md`

## Context

Traditional IDEs center their workflows on source editing. The product goal is to help developers understand and navigate software architecture, particularly in agent-assisted development workflows.

## Decision

`architecture-ide` is an architecture-first desktop IDE and not a source-code editor. It will not become a traditional text editor, source editor or automatic refactoring tool. The MVP focuses on source-derived physical/logical architecture visualization and structural analysis.

## Consequences

- The Architecture Graph, not the editor buffer or AST, is the core product artifact.
- The frontend prioritizes Explorer, Architecture Canvas, Inspector, warnings and Analysis.
- AI is not permitted to create facts in the deterministic analysis pipeline.
- Future agents may help design/evolve architecture, but proposed intent must remain distinct from verified source-derived facts.
