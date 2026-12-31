---
"@biomejs/biome": patch
---

Fixed [#12948](https://github.com/biomejs/biome/issues/12948). [`useMathMinMax`](https://biomejs.dev/linter/rules/use-math-min-max/) now resolves property and tuple element types across destructured parameters, destructured local variables, and member expressions instead of depending on where the value is destructured.
