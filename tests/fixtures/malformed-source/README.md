# Malformed Source Fixture

**Purpose:** Test handling of syntactically incorrect source files.

**Structure:**
```
malformed-source/
├── Cargo.toml
└── src/
    ├── valid.rs (syntactically correct)
    └── malformed.rs (syntax errors)
```

**Expected discovery:**
- Both files discovered (parsing happens after discovery)
- valid.rs parses successfully
- malformed.rs produces parser errors/warnings

**Expected graph nodes:**
- Project: malformed-source
- Package: malformed-source
- File: valid.rs (parsed successfully)
- File: malformed.rs (parser errors)

**Expected graph edges:**
- Project Contains Package
- Package Contains File (both)

**Warnings expected:**
- Parser errors for malformed.rs
- File still included in snapshot but marked as not parsed
- Other files should still be processed

**Tests:**
- Malformed files don't crash indexing
- Valid files in same project still processed
- Structured warnings produced with location info