---
"@biomejs/biome": patch
---

Fixed [#11942](https://github.com/biomejs/biome/issues/11942): [`useArrayLiterals`](https://biomejs.dev/linter/rules/use-array-literals/) no longer offers a fix for `Array(...args)`, `Array(x, ...args)`, and other calls whose spread arguments may expand to a single argument. The rule still reports them, but rewriting `Array(...args)` to `[...args]` changes the result when `args` is a single number.
