---
"@biomejs/biome": patch
---

Fixed [#11937](https://github.com/biomejs/biome/issues/11937): [`noUselessElse`](https://biomejs.dev/linter/rules/no-useless-else/) now keeps the braces around block-scoped declarations when removing an `else` clause, so they don't conflict with names in the enclosing scope.
