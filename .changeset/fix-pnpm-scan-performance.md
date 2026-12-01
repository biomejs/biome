---
"@biomejs/biome": patch
---

Fixed [#13588](https://github.com/biomejs/biome/issues/13588): rules that scan the project, such as [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/), are fast again in projects installed with pnpm. Biome no longer walks the same `node_modules` package once for every symbolic link to it, and the CLI no longer prepares to watch dependency folders that it never watches.
