---
"@biomejs/biome": patch
---

Added the nursery rule [`noDuplicateLogicalOperands`](https://biomejs.dev/linter/rules/no-duplicate-logical-operands/), which reports an operand of `&&` or `||` that repeats the operand right before it, such as `isReady && isReady`.
