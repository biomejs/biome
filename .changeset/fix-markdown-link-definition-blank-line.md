---
"@biomejs/biome": patch
---

Changed the Markdown formatter to separate a link reference definition from the block that follows it with a blank line, as Prettier does. Consecutive link reference definitions stay on adjacent lines.

```diff
  [a]: b
+
  foo
```
