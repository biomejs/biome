---
"@biomejs/biome": patch
---

Added the nursery rule [`useSetHas`](https://biomejs.dev/linter/rules/use-set-has/), which reports arrays that can become a `Set` when `includes()` is called on them repeatedly.

```js
const allowed = ["read", "write"];
const isAllowed = (permission) => allowed.includes(permission);
```
