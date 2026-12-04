# Basic Rust Package Fixture

**Purpose:** Single Cargo package with library target.

**Expected discovery:**
- 1 Project (Cargo package)
- 1 Package (basic-project)
- Files: Cargo.toml, src/lib.rs

**Expected graph nodes:**
- Project: basic-project
- Package: basic-project
- File: Cargo.toml
- File: src/lib.rs
- Module: basic-project (library)

**Expected graph edges:**
- Project Contains Package
- Package Contains Module
- Module Contains File (src/lib.rs)
- File Contains Symbol (hello, utils::add)

**No manifest conflicts, no ignore rules needed.**