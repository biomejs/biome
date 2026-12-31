---
"@biomejs/biome": patch
---

Fixed [#13900](https://github.com/biomejs/biome/issues/13900): the safe fix of [`useArrowFunction`](https://biomejs.dev/linter/rules/use-arrow-function/) no longer deletes the code after a `return` statement.

```js
const createCounter = function () {
  return { increment: increment };

  function increment() {
    return 1;
  }
};
```
