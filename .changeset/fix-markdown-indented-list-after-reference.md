---
"@biomejs/biome": patch
---

Fixed [#13674](https://github.com/biomejs/biome/issues/13674). Biome now parses an indented ordered list immediately following a Markdown link reference definition.

```md
[a]: b
 1. c
```
