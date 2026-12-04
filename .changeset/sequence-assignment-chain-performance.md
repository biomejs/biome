---
"@biomejs/biome": patch
---

Improved the performance of the JavaScript formatter on long comma-separated chains of assignments, such as `a = 1, b = 2, c = 3, ...` or `for (i = 0, j = 0, ...;;)`. Formatting time no longer grows quadratically with the length of the chain.

The formatter now also keeps the parentheses around assignments in a `for` head sequence that a type-cast comment wraps in parentheses, matching Prettier.

```diff
- for (/** @type {X} */ (a = 1, b); ;) {}
+ for (/** @type {X} */ ((a = 1), b); ;) {}
```
