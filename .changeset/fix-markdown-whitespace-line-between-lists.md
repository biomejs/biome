---
"@biomejs/biome": patch
---

Fixed [#13671](https://github.com/biomejs/biome/issues/13671): the Markdown parser no longer reports a false "Expected a list item" diagnostic when a line containing only whitespace separates two lists with different markers.

```md
- a
 
 * b
```
