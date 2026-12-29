---
"@biomejs/biome": patch
---

Fixed parsing of `await` as an identifier in scripts outside async functions: `await(a)`, ``await`x` ``, `await + 1`, `await / 2`, `await++`, and `for (await of a)` now parse, and the formatter prints them as `(await)(a)` at the start of a statement.
