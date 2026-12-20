---
"@biomejs/biome": patch
---

Fixed [#13760](https://github.com/biomejs/biome/issues/13760): [`noMisusedPromises`](https://biomejs.dev/linter/rules/no-misused-promises/) no longer reports false positives when a function returns an object or class whose methods or accessors return promises. Returns inside those nested methods no longer affect the enclosing function's inferred return type.
