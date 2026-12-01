---
"@biomejs/biome": patch
---

Fixed [#13588](https://github.com/biomejs/biome/issues/13588): rules that scan the project, such as [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/), are no longer slower in projects installed with pnpm than they were in Biome 2.6.8. Biome now reads each package inside `node_modules` once, instead of following the symbolic links between packages.
