# Nested Projects Fixture

**Purpose:** Cargo workspace with nested project directories.

**Structure:**
```
nested-projects/
├── Cargo.toml (workspace root)
└── outer/
    ├── inner/ (package)
    └── another/ (package)
```

**Expected discovery:**
- 1 Project (workspace root)
- 2 Packages (inner, another)
- Workspace member paths with nested structure

**Expected graph nodes:**
- Project: nested-projects (workspace)
- Package: inner
- Package: another
- Directories: outer (physical)

**Expected graph edges:**
- Workspace Contains Project
- Project Contains Package (inner, another)
- Physical Contains Directory (outer contains inner, another)

**Manifest detection:**
- Root Cargo.toml with workspace members using glob pattern
- Member packages in nested directories

**Tests:** Physical vs Logical projection with nested directories.