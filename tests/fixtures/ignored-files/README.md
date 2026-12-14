# Ignored Files Fixture

**Purpose:** Test .gitignore, .ignore, and .archide.ignore handling.

**Structure (tracked by git):**
```
ignored-files/
├── Cargo.toml
├── .gitignore
├── .ignore
├── .archide.ignore
├── local-config.toml
├── src/
│   ├── lib.rs
│   └── ignored-by-archide.archide-ignore.rs
├── build/
│   └── ignored-by-ignore.tmp
└── (target/ is excluded by .gitignore and not tracked)
```

**Expected discovery:**
- Files matching ignore patterns should be excluded
- Only src/lib.rs should be discovered as source code
- Files ignored by .gitignore (local-config.toml, target/) are excluded
- Files ignored by .ignore (build/) are excluded
- Files ignored by .archide.ignore (*.archide-ignore.rs) are excluded
- All exclusions are reported as WarningCode::ExcludedByIgnoreRule

**Expected graph nodes:**
- Project: ignored-files
- Package: ignored-files
- File: Cargo.toml
- File: src/lib.rs (included)
- File: .gitignore (config, not source)
- File: .ignore (config, not source)
- File: .archide.ignore (config, not source)

**Expected graph edges:**
- Project Contains Package
- Package Contains File (only non-ignored)

**Tests:**
- .gitignore patterns respected (reported as ExcludedByIgnoreRule)
- .ignore patterns respected (reported as ExcludedByIgnoreRule)
- .archide.ignore patterns respected (reported as ExcludedByIgnoreRule)
- Custom ignore patterns work
- Negated patterns (if supported)