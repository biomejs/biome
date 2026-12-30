---
"@biomejs/biome": patch
---

Fixed [#13706](https://github.com/biomejs/biome/issues/13706). [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/) now reports unhandled promises from calls like `client.jobs.run()` when TypeScript declares `jobs` as a getter.
