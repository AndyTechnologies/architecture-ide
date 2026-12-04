# Mixed Language Project Fixture

**Purpose:** Project with both Rust (backend) and TypeScript/React (frontend).

**Structure:**
```
mixed-language-project/
├── Cargo.toml (Rust backend)
├── src/
│   └── main.rs
└── client/ (TypeScript/React frontend)
    ├── package.json
    ├── tsconfig.json
    ├── tsconfig.node.json
    └── src/
        ├── main.tsx
        └── App.tsx
```

**Expected discovery:**
- 2 Projects:
  - Rust project (Cargo package)
  - TypeScript project (npm package with Vite)
- 2 Packages (one per language)
- Multiple manifests: Cargo.toml, package.json, tsconfig.json

**Expected graph nodes:**
- Project: mixed-language-project (Rust)
- Project: mixed-language-client (TypeScript)
- Package: mixed-language-project (Rust)
- Package: mixed-language-client (TypeScript)
- Modules per language

**Expected graph edges:**
- Each project contains its package
- Language detection: Rust + TypeScript
- Cross-language communication: TypeScript -> Rust (via IPC/HTTP)

**Manifest detection:**
- Cargo.toml for Rust
- package.json + tsconfig.json for TypeScript
- Vite config for build

**No ignore rules needed.**