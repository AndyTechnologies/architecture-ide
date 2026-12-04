# Phase 08 — Performance, Platform Hardening & Release Candidate

**Goal:** validate the MVP on supported desktop platforms and representative workloads.

## Scope

- Benchmark small, medium and large workspaces.
- Include at least one large real repository, with Linux kernel analysis as a target experiment rather than an unqualified compatibility promise.
- Profile discovery, file read/hash, parsing, extraction, resolution, graph, layout, SQLite, IPC and rendering independently.
- Tune bounded worker/session concurrency and memory lifetime.
- Test Linux, macOS and Windows path/permission/symlink/database behavior.
- Review Tauri capabilities, CSP, path validation and untrusted manifest handling.
- Record language capability limits, known warnings and performance baselines.
- Package and smoke-test the desktop application.

## Acceptance criteria

- All quality gates in `TESTING_PERFORMANCE_SECURITY.md` pass.
- Benchmark reports include OS, hardware, dataset, toolchain, analyzer and grammar versions.
- No unbounded queue or unbounded worker growth is observed in tested workloads.
- Large graph UI uses aggregation/viewport rendering and stays within measured responsiveness goals.
- All declared platforms build and pass smoke tests.
- Release documentation states exactly which language/resolution capabilities are supported and which remain unknown/deferred.
