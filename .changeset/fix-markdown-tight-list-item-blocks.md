---
"@biomejs/biome": patch
---

Fixed the Markdown formatter adding a blank line after a heading or thematic break inside a list item, which turned a tight list into a loose one and changed the rendered HTML. Blocks of a tight list item now stay on adjacent lines, and blocks of a loose list item are separated by blank lines, as Prettier does.

```diff
  - a
  - # b
-
  - c
```
