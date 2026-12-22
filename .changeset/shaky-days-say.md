---
"@biomejs/biome": patch
---

Added the [`noUselessIteratorToArray`](https://biomejs.dev/linter/rules/no-useless-iterator-to-array/) nursery rule. It reports unnecessary calls to `.toArray()` where you can use an iterator directly.

```js
const unique = new Set(items.values().toArray());
```
