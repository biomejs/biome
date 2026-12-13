---
"@biomejs/biome": patch
---

Fixed [#13741](https://github.com/biomejs/biome/issues/13741): [`useConsistentTypeDefinitions`](https://biomejs.dev/linter/rules/use-consistent-type-definitions/) now preserves comments and newlines around `=` and `{` when converting a `type` alias to an `interface`.
