---
"@biomejs/biome": patch
---

Fixed [#13963](https://github.com/biomejs/biome/issues/13963): [`noMisusedPromises`](https://biomejs.dev/linter/rules/no-misused-promises/) now flags async callbacks passed to `Array.prototype.some`, `findIndex`, `findLast`, and `findLastIndex`, as well as supported conditional and `forEach` callbacks on `ReadonlyArray<T>`, `readonly T[]`, and tuple receivers.
