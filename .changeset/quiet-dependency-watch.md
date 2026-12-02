---
"@biomejs/biome": patch
---

Fixed [#13588](https://github.com/biomejs/biome/issues/13588): rules that scan the project, such as [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/), are faster in projects with many dependencies. The CLI no longer prepares to watch dependency folders when it doesn't watch the project.
