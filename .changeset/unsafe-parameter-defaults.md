---
"@biomejs/biome": patch
---

Fixed [#11934](https://github.com/biomejs/biome/issues/11934): The fix of [`noUselessUndefined`](https://biomejs.dev/linter/rules/no-useless-undefined/) for `= undefined` parameter defaults is now marked unsafe, because removing a default changes `arguments` and `Function.prototype.length`.
