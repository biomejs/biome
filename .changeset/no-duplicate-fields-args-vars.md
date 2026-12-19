---
"@biomejs/biome": patch
---

Fixed [#12351](https://github.com/biomejs/biome/issues/12351): [`noDuplicateFields`](https://biomejs.dev/linter/rules/no-duplicate-fields/) no longer reports duplicate arguments and variables, since [`noDuplicateArgumentNames`](https://biomejs.dev/linter/rules/no-duplicate-argument-names/) and [`noDuplicateVariableNames`](https://biomejs.dev/linter/rules/no-duplicate-variable-names/) already report them.
