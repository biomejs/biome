---
"@biomejs/biome": patch
---

Fixed [#13382](https://github.com/biomejs/biome/issues/13382): the safe fix of [`useObjectSpread`](https://biomejs.dev/linter/rules/use-object-spread/) is no longer offered when the replacement would start with `(` right after a statement that isn't terminated by a semicolon, because automatic semicolon insertion turned it into a call on the previous line.
