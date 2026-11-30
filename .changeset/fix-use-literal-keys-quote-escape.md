---
"@biomejs/biome": patch
---

Fixed [#13548](https://github.com/biomejs/biome/issues/13548): the unsafe fix of [`useLiteralKeys`](https://biomejs.dev/linter/rules/use-literal-keys/) now escapes `"` and `'` when it turns a computed key into a string literal. `['a"b']` and `` [`a"b`] `` are rewritten to `"a\"b"` instead of invalid syntax. A computed key that contains a raw line break is left unchanged.
