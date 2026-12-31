---
"@biomejs/biome": patch
---

Fixed [#13932](https://github.com/biomejs/biome/issues/13932): The safe fix of [`useExponentiationOperator`](https://biomejs.dev/linter/rules/use-exponentiation-operator/) no longer produces invalid code when the result starts with `{`, `function`, or `class` at the start of a statement, an arrow function body, or an `export default` declaration. The fix now adds parentheses in these places:

```diff
- const area = (name) => Math.pow({ small: 2, large: 3 }[name], 2);
+ const area = (name) => ({ small: 2, large: 3 }[name] ** 2);
```
