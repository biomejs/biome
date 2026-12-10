---
"@biomejs/biome": patch
---

Changed the Markdown formatter to separate a list from a block that directly follows it with a blank line, as Prettier does. Lazy continuation lines of the list's last item stay attached.

```diff
  - a
+
  # h
```
