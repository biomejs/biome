---
"@biomejs/biome": patch
---

Added the nursery rule [`noInstanceofBuiltins`](https://biomejs.dev/linter/rules/no-instanceof-builtins/), which reports unreliable `instanceof` checks against built-in constructors. The existing [`useIsArray`](https://biomejs.dev/linter/rules/use-is-array/) rule continues to handle arrays.

```js
value instanceof String;
```
