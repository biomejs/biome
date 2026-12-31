---
"@biomejs/biome": patch
---

Fixed the Markdown formatter losing a space of indentation when a list marker is on its own line. The following content now stays inside the list item.

Formatter output before and after the fix:

```diff
 -
- foo
+  foo
```
