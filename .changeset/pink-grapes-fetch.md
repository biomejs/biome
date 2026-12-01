---
"@biomejs/biome": patch
---

Fixed [#10716](https://github.com/biomejs/biome/issues/10716): `biome migrate` now migrates `"recommended": true` to `"preset": "recommended"` regardless of the whitespace and comments around the value. Previously, configurations such as `{ "recommended": true }` were migrated to `"preset": "none"`, which disabled the recommended rules.
