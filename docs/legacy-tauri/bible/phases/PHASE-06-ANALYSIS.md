# Phase 06 — Architecture Analysis

**Goal:** provide useful graph-derived diagnostics without mixing judgments with extracted facts.

## Scope

- Incoming/outgoing dependency counts.
- Isolated nodes.
- Unresolved and ambiguous import summaries.
- Known external dependency counts.
- Directed dependency cycle detection.
- Descriptive fan-in/fan-out and coupling indicators.
- Navigation from diagnostics to affected nodes/edges and source evidence.

## Acceptance criteria

- Each metric has a documented definition and direction convention.
- Metrics are deterministic and independently unit-tested.
- Diagnostics link to the exact graph items that caused them.
- The UI distinguishes structural facts from derived metrics and warnings.
- No unsupported “quality score” or AI recommendation is presented.
