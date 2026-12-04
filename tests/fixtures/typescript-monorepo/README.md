# TypeScript Monorepo Fixture

**Purpose:** pnpm/yarn/npm workspaces with TypeScript project references.

**Structure:**
```
typescript-monorepo/
├── package.json (workspaces: ["packages/*"])
├── tsconfig.json (project references)
├── packages/
│   ├── core/ (library, no deps)
│   ├── ui/   (library, depends on core)
│   └── api/  (library, depends on core)
```

**Expected discovery:**
- 1 Project (TypeScript monorepo)
- 3 Packages (@monorepo/core, @monorepo/ui, @monorepo/api)
- Manifest: package.json (root with workspaces), tsconfig.json (references)
- Files: 3x package.json, 3x tsconfig.json, source files

**Expected graph nodes:**
- Project: typescript-monorepo
- Package: @monorepo/core
- Package: @monorepo/ui
- Package: @monorepo/api
- Module: core, ui, api (each package is a module)
- Files: package.json, tsconfig.json, source files

**Expected graph edges:**
- Project Contains Package (core, ui, api)
- Package DependsOn Package (ui -> core, api -> core)
- TypeScript project references (ui -> core, api -> core)
- Module Contains File

**Manifest detection:**
- Root package.json with workspaces field
- TypeScript project references in tsconfig.json
- Package-level package.json with workspace:* dependencies

**No ignore rules needed.**