---
"@biomejs/biome": patch
---

Fixed [#13382](https://github.com/biomejs/biome/issues/13382): the fix of [`useObjectSpread`](https://biomejs.dev/linter/rules/use-object-spread/) no longer turns the end of the previous statement into a function call. The fix now adds a `;` when the previous statement doesn't end with one.

```diff
  const result = f
- Object.assign({}, { a: 1 })
+ ;({ a: 1 })
```
