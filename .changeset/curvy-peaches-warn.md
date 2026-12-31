---
"@biomejs/biome": patch
---

Fixed `biome check` and `biome ci` ignoring `--only` and `--skip` when deciding whether to scan the project. For example, `biome check --only=suspicious/noImportCycles` now reports import cycles, and skipping the only enabled project rule no longer triggers a project scan.
