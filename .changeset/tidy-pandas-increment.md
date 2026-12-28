---
"@biomejs/biome": patch
---

Fixed [#13893](https://github.com/biomejs/biome/issues/13893): the nursery rule [`noDeclarationsBeforeEarlyExit`](https://biomejs.dev/linter/rules/no-declarations-before-early-exit/) no longer reports declarations whose initializer explicitly mutates state, such as `const ticket = ++sequence.current;`, because the mutation must still happen on the early-exit path.
