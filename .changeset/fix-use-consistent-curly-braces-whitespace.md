---
"@biomejs/biome": patch
---

Fixed [`useConsistentCurlyBraces`](https://biomejs.dev/linter/rules/use-consistent-curly-braces/) so string literal children in JSX keep their curly braces when they have leading or trailing whitespace, avoiding fixes that would drop spaces at JSX line boundaries (such as `{" · "}` or `{"Hello "}`).
