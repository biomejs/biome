---
"@biomejs/biome": patch
---

Fixed [#10800](https://github.com/biomejs/biome/issues/10800): [`noUnknownFunction`](https://biomejs.dev/linter/rules/no-unknown-function/) no longer reports SCSS functions that a file loads from another file with `@use "..." as *` or `@import`.

```scss
@use "functions" as *;

.a {
  width: to-px(2);
}
```
