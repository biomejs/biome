---
"@biomejs/biome": patch
---

Fixed [#11937](https://github.com/biomejs/biome/issues/11937): [`noUselessElse`](https://biomejs.dev/linter/rules/no-useless-else/) no longer offers a fix when moving the declarations of the `else` block into the enclosing scope would redeclare a name of that scope or shadow a variable that the enclosing scope uses.
