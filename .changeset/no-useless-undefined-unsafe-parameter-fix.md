---
"@biomejs/biome": patch
---

Fixed [#11934](https://github.com/biomejs/biome/issues/11934): the fix of [`noUselessUndefined`](https://biomejs.dev/linter/rules/no-useless-undefined/) for parameter defaults such as `function foo(a = undefined) {}` is now unsafe. Removing the default can change the function's `length` and, in sloppy mode, how `arguments` tracks the parameter.
