---
"@biomejs/biome": patch
---

Fixed [#13674](https://github.com/biomejs/biome/issues/13674): the Markdown parser no longer reports "Parser made no progress" when an indented ordered list starting at `1` directly follows a link reference definition.

```md
[a]: b
 1. c
```
