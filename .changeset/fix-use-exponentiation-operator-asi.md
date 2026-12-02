---
"@biomejs/biome": patch
---

Fixed [#13376](https://github.com/biomejs/biome/issues/13376): the fix of [`useExponentiationOperator`](https://biomejs.dev/linter/rules/use-exponentiation-operator/) no longer merges the result into the previous statement when that statement doesn't end with a semicolon. The fix now inserts a `;` before a result that starts with a token such as `(`.

```diff
  const r = f
- Math.pow(1 + 2, 3);
+ ;(1 + 2) ** 3;
```
