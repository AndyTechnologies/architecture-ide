# Rust Workspace Fixture

**Purpose:** Cargo workspace with multiple crates (library + binary).

**Structure:**
```
rust-workspace/
├── Cargo.toml (workspace root)
├── crates/
│   ├── core/ (library)
│   ├── api/  (library, depends on core)
│   └── cli/  (binary, depends on api + core)
```

**Expected discovery:**
- 1 Project (Cargo workspace)
- 3 Packages (core, api, cli)
- Files: Cargo.toml (root), 3x Cargo.toml (crates), src files

**Expected graph nodes:**
- Project: rust-workspace (workspace)
- Package: core (library)
- Package: api (library)
- Package: cli (binary)
- Modules for each crate

**Expected graph edges:**
- Workspace Contains Project
- Project Contains Package (core, api, cli)
- Package DependsOn Package (api -> core, cli -> api, cli -> core)
- Package Contains Module (per crate)
- Module Contains File

**Manifest detection:**
- Root Cargo.toml with workspace members
- Member crates with path dependencies

**No ignore rules needed.**