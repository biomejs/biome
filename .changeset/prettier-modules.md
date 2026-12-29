---
"@biomejs/biome": patch
---

Fixed the formatting of imports and exports to match Prettier. Biome now keeps an empty `with {}`, keeps `with { type: "json" }` on one line, and keeps import attributes expanded when a line break follows `{`. Comments around import attributes, empty `{}` imports, export specifiers and decorators after `export` are placed like Prettier.

```diff
- import data from "./some/long/path/to/a/generated/data/file/in/the/project.json" with {
-   type: "json",
- };
+ import data from "./some/long/path/to/a/generated/data/file/in/the/project.json" with { type: "json" };
```
