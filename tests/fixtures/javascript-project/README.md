# JavaScript Project Fixture

**Purpose:** Simple JavaScript project with npm package.json and CommonJS modules.

**Expected discovery:**
- 1 Project (npm package)
- 1 Package (javascript-project)
- Files: package.json, src/index.js, src/utils.js

**Expected graph nodes:**
- Project: javascript-project
- Package: javascript-project
- File: package.json
- File: src/index.js
- File: src/utils.js
- Module: index, utils

**Expected graph edges:**
- Project Contains Package
- Package Contains Module (index, utils)
- Module Contains File
- Module Imports Module (index -> utils)
- Module Imports External (index -> lodash, axios)

**Manifest detection:**
- package.json with dependencies and devDependencies
- CommonJS require() imports

**No ignore rules needed.**