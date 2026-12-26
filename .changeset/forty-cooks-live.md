---
"@biomejs/biome": patch
---

Fixed [#13741](https://github.com/biomejs/biome/issues/13741). The [`useConsistentTypeDefinitions`](https://biomejs.dev/linter/rules/use-consistent-type-definitions/) fix now preserves comments when converting type aliases to interfaces and keeps the opening brace outside line comments.
