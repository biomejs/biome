---
"@biomejs/biome": patch
---

Fixed [#11940](https://github.com/biomejs/biome/issues/11940): Changed [`useShorthandFunctionType`](https://biomejs.dev/linter/rules/use-shorthand-function-type/) from a safe fix to an unsafe fix, because converting an interface with a call signature into a `type` alias breaks declaration merging and module/global augmentations.
