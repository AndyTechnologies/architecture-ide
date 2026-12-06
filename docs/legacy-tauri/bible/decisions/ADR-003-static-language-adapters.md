# ADR-003 — Static, capability-based language adapters

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `INDEXING_AND_LANGUAGE_ADAPTERS.md`, `TESTING_PERFORMANCE_SECURITY.md`

## Context

The product must support multiple languages and must allow new languages to be added incrementally. Project code must not be executed to reconstruct architecture.

## Decision

Use Tree-sitter with language-specific grammars and capability-based adapters. MVP primary languages are Rust, TypeScript (including TSX) and JavaScript (including JSX). The MVP implements source-declared imports plus practical Level B resolution for supported configurations. Deep semantic analysis is deferred.

The engine reads source, manifests and supported configuration files only. It does not run scripts, package managers, builds, compilers, tests or Git hooks.

## Consequences

- Adapter capabilities are independently advertised; a language need not implement every feature.
- Unsupported syntax/resolution produces warnings.
- Unresolved/ambiguous references do not become guessed confirmed edges.
- Compiler/language-service integrations are future optional capabilities.
