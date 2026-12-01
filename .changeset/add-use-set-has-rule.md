---
"@biomejs/biome": patch
---

Added the nursery rule [`useSetHas`](https://biomejs.dev/linter/rules/use-set-has/), which reports arrays that are only used to check whether they contain a value with `includes()`, and suggests a `Set` with its `has()` method instead.

```js
const allowed = ["read", "write"];
const isAllowed = (permission) => allowed.includes(permission);
```
