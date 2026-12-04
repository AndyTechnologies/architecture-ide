# Ignored Files Fixture

**Purpose:** Test .gitignore, .ignore, and .archide.ignore handling.

**Structure:**
```
ignored-files/
├── Cargo.toml
├── .gitignore
├── src/lib.rs (included)
├── target/ignored.rs (ignored by .gitignore)
├── local-config.toml (ignored by .gitignore)
└── test-output/ (ignored by .gitignore)
```

**Expected discovery:**
- Files matching ignore patterns should be excluded
- Only src/lib.rs should be discovered
- target/, local-config.toml should be skipped

**Expected graph nodes:**
- Project: ignored-files
- Package: ignored-files
- File: Cargo.toml
- File: src/lib.rs (included)
- File: .gitignore (config, not source)

**Expected graph edges:**
- Project Contains Package
- Package Contains File (only non-ignored)

**Tests:**
- .gitignore patterns respected
- .ignore patterns respected (if present)
- .archide.ignore generated if absent
- Custom ignore patterns work
- Negated patterns (if supported)