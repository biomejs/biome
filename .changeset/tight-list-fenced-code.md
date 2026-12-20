---
"@biomejs/biome": patch
---

Fixed [#13801](https://github.com/biomejs/biome/issues/13801): the Markdown formatter no longer adds a blank line before or after a fenced code block in a tight list item, matching Prettier. At the top level, a paragraph following a fenced code block now starts after a blank line.

```diff
 - list 1
-
   ```bash
   echo hey
   ```
 - list 2
```
