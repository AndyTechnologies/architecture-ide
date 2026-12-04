# Symlinks Fixture

**Purpose:** Test symlink handling during file discovery.

**Structure:**
```
symlinks/
├── Cargo.toml
├── src/
│   ├── lib.rs (real file)
│   └── symlink_to_lib.rs -> lib.rs (file symlink)
└── linked_src -> src (directory symlink)
```

**Expected discovery:**
- Symlinks not followed by default (policy)
- Real files discovered: Cargo.toml, src/lib.rs
- Symlinks should be detected but not traversed

**Expected graph nodes:**
- Project: symlinks
- Package: symlinks
- File: Cargo.toml
- File: src/lib.rs (real)
- Symlink: src/symlink_to_lib.rs (detected, not followed)
- Symlink: linked_src -> src (detected, not followed)

**Tests:**
- Symlink detection without following
- No infinite loops from circular symlinks
- Symlink metadata recorded (target path)
- Configurable follow_symlinks option