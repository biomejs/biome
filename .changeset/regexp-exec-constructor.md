---
"@biomejs/biome": patch
---

Fixed [#8285](https://github.com/biomejs/biome/issues/8285): [`useRegexpExec`](https://biomejs.dev/linter/rules/use-regexp-exec/) now reports `String#match()` calls that receive a regular expression created with `RegExp()` or `new RegExp()`, when it is known to have no `g` flag.

```js
"something".match(new RegExp("thing"));
```
