---
"@biomejs/biome": patch
---

Fixed [#4802](https://github.com/biomejs/biome/issues/4802): `biome migrate` now loads JavaScript configurations that export a promise, such as those created with `@antfu/eslint-config`. It also loads configurations with cyclic references in read-only properties, which previously failed with the error `Converting circular structure to JSON`.
