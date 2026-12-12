---
"@biomejs/biome": patch
---

Fixed [`useNullishCoalescing`](https://biomejs.dev/linter/rules/use-nullish-coalescing/) to recognize the checks it reports through optional chaining, bracket access, parentheses, and type assertions, such as `a?.b != null ? a.b : c`, to skip subjects that contain a call, and to withhold fixes that would drop comments or break the code.
