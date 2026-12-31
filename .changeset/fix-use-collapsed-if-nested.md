---
"@biomejs/biome": patch
---

Fixed [#13931](https://github.com/biomejs/biome/issues/13931): the safe fix of [`useCollapsedIf`](https://biomejs.dev/linter/rules/use-collapsed-if/) no longer writes a condition twice when three or more `if` statements are nested.
