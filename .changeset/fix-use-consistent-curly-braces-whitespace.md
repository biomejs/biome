---
"@biomejs/biome": patch
---

Fixed [#13848](https://github.com/biomejs/biome/issues/13848): [`useConsistentCurlyBraces`](https://biomejs.dev/linter/rules/use-consistent-curly-braces/) now preserves curly braces on JSX string literal children with leading or trailing whitespace (such as `{" · "}` or `{"Hello "}`).

