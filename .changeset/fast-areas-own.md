---
"@biomejs/biome": patch
---

Fixed [#13929](https://github.com/biomejs/biome/issues/13929): [`useConsistentCurlyBraces`](https://biomejs.dev/linter/rules/use-consistent-curly-braces/) no longer reports strings that contain escape sequences, such as `{"Hello\nAda"}`.
