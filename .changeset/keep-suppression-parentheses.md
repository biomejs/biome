---
"@biomejs/biome": patch
---

Fixed [#2962](https://github.com/biomejs/biome/issues/2962): the JavaScript formatter no longer moves a `biome-ignore` comment out of the parentheses that enclose it. Before, it moved the comment in front of the `(`, where it no longer applied to the expression inside.

```ts
return (
  (
    // biome-ignore lint/suspicious/noAssignInExpressions: cached
    await (promise ??= load())
  ).map(toName)
);
```

is now formatted as

```ts
return (
  // biome-ignore lint/suspicious/noAssignInExpressions: cached
  await (promise ??= load())
).map(toName);
```
