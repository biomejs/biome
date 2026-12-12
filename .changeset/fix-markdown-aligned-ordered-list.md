---
"@biomejs/biome": patch
---

Changed the Markdown formatter to keep the content of an aligned ordered list at the indent width, as Prettier does. A list is aligned when its content starts at a multiple of the indent width in the source, or when its first item has more than one space after the marker.

```diff
-  1. c
-  2. d
+ 1.  c
+ 2.  d
```
