---
"@biomejs/biome": patch
---

Fixed the Markdown formatter moving the content of an aligned ordered list off its indent column. When the items' content starts at a column divisible by the indent width, the markers are now padded so the content stays at that column.

```diff
-  1. c
-  2. d
+ 1.  c
+ 2.  d
```
