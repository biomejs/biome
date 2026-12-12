---
"@biomejs/biome": patch
---

Changed the Markdown formatter to separate adjacent blocks inside a block quote with a blank `>` line, as Prettier does. With `proseWrap` set to `always` or `never`, this also fixes a block after a thematic break, fenced code block, or link reference definition losing its `>` marker and moving out of the quote.

```diff
  > ---
- foo
+ >
+ > foo
```
