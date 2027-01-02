---
"@biomejs/biome": patch
---

Fixed [#12808](https://github.com/biomejs/biome/issues/12808): [`useMathMinMax`](https://biomejs.dev/linter/rules/use-math-min-max/) now treats non-spread `Math.min()` and `Math.max()` calls as repeatable operands when their arguments are repeatable, enabling autofixes for nested comparisons such as `val < Math.max(min, val) ? Math.max(min, val) : val`.
