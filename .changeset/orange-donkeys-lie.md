---
"@biomejs/biome": minor
---

Improved the unsafe fix of [`useValidAriaProps`](https://biomejs.dev/linter/rules/use-valid-aria-props/), as requested in [#13109](https://github.com/biomejs/biome/issues/13109). The fix now corrects an attribute name that contains a single typo, instead of removing the attribute. It still removes the attribute when no single valid name matches, or when the element already has the valid attribute.

```diff
- <input aria-labeledby="name-label" type="text" />
+ <input aria-labelledby="name-label" type="text" />
```
