---
"@biomejs/biome": patch
---

Fixed [#13753](https://github.com/biomejs/biome/issues/13753) where the language server could take longer than normal to report the first diagnostics in projects with many directories under `node_modules`.
