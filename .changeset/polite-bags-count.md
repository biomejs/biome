---
"@biomejs/biome": patch
---

[`useNullishCoalescing`](https://biomejs.dev/linter/rules/use-nullish-coalescing/) now reports truthiness checks such as `x ? x : y` and `||=` on properties, and offers a safe fix when the value can't be a falsy primitive, such as an array or a `Date`.
