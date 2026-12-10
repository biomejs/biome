---
"@biomejs/biome": patch
---

Fixed [#11947](https://github.com/biomejs/biome/issues/11947): [`noDuplicateObjectKeys`](https://biomejs.dev/linter/rules/no-duplicate-object-keys/) and [`noDuplicateClassMembers`](https://biomejs.dev/linter/rules/no-duplicate-class-members/) now compare numeric names by the property they define. For example, `{ 0x1: "a", 1: "b" }` and `{ 1n: "a", 1: "b" }` are now reported, and `{ "0x1": "a", 0x1: "b" }` is no longer reported.
