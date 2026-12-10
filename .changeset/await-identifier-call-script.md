---
"@biomejs/biome": patch
---

Fixed parsing of `await` as an identifier in scripts: `await(a)` outside an async function is a call, and the formatter prints it as `(await)(a)`.
