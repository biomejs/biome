---
"@biomejs/biome": patch
---

Fixed the Markdown formatter's thematic break marker inside lists. A break now uses `***` or `---`, alternating between adjacent lists like their bullets do, and a list item that starts with a break keeps the `-` bullet instead of switching to `+`.

```diff
- + ---
+ - ***
```
