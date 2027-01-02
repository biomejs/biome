---
"@biomejs/biome": patch
---

Fixed [#13848](https://github.com/biomejs/biome/issues/13848): [`useConsistentCurlyBraces`](https://biomejs.dev/linter/rules/use-consistent-curly-braces/) no longer removes curly braces around JSX child string literals that have leading or trailing whitespace (such as `{" · "}` or `{"Hello "}`), preserving significant spacing around adjacent elements.
