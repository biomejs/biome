---
"@biomejs/biome": patch
---

Fixed [#13087](https://github.com/biomejs/biome/issues/13087): type inference now resolves the results of `Object.entries()` and `Object.values()` on objects with an index signature, such as `Record<number, Player>`. Type-aware rules like [`useExhaustiveSwitchCases`](https://biomejs.dev/linter/rules/use-exhaustive-switch-cases/) now check values taken from these calls.
