# No Manifest Project Fixture

**Purpose:** Source files without any recognized manifest (Cargo.toml, package.json, etc.).

**Expected discovery:**
- 1 Project (inferred)
- 0 Packages (no manifest)
- Files discovered via filesystem traversal

**Expected graph nodes:**
- Project: no-manifest-project (inferred)
- File: src/main.rs
- File: src/utils.rs
- Module: inferred from file structure

**Expected graph edges:**
- Project Contains File (physical)
- Module Contains File (logical, inferred)

**Manifest detection:**
- No Cargo.toml, package.json, tsconfig.json
- Should be detected as inferred project
- Language detection via file extension

**Tests:** Inferred project handling, language detection without manifest.