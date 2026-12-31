---
"@biomejs/biome": patch
---

Fixed the Markdown formatter adding a blank line after a heading, thematic break, or link reference definition in a list item, which turned a tight list into a loose one.

```diff
  - a
  - # b
-
  - c
```
