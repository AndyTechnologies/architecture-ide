# Multiple Manifests Fixture

**Purpose:** Multiple independent Cargo packages in one workspace root (no workspace root Cargo.toml).

**Structure:**
```
multiple-manifests/
├── service-a/ (Cargo package)
├── service-b/ (Cargo package)
└── shared/    (Cargo package, dependency of both)
```

**Expected discovery:**
- 3 Projects (each Cargo.toml is a separate project root)
- 3 Packages (service-a, service-b, shared)
- No workspace root Cargo.toml

**Expected graph nodes:**
- Project: service-a
- Project: service-b
- Project: shared
- Package: service-a, service-b, shared

**Expected graph edges:**
- Each project contains its package
- Package DependsOn Package (service-a -> shared, service-b -> shared)
- No workspace-level containment

**Manifest detection:**
- Each subdirectory has its own Cargo.toml
- Path dependencies between them

**Note:** This tests handling of multiple independent manifests at the same level.