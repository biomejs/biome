---
"@biomejs/biome": patch
---

Fixed suppression comment parsing so case-insensitive and underscore variants (such as `BIOME-IGNORE`, `biome_ignore`, and `biome-ignore-ALL`) are no longer silently dropped, and multi-line block comments with multiple directives or earlier prose mentioning `biome-ignore` now compute accurate directive and reason ranges.
