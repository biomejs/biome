---
"@biomejs/biome": patch
---

Fixed [#12808](https://github.com/biomejs/biome/issues/12808): [`useMathMinMax`](https://biomejs.dev/linter/rules/use-math-min-max) now treats unshadowed `Math.min()` and `Math.max()` calls as repeatable operands and flattens nested calls of the same method when applying its unsafe fix.
