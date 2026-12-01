---
"@biomejs/biome": patch
---

Fixed [#13527](https://github.com/biomejs/biome/issues/13527): the fix of [`noProcessGlobal`](https://biomejs.dev/linter/rules/no-process-global/) now adds the `process` import at the top level of the module instead of inside a TypeScript namespace.
