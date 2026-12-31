---
"@biomejs/biome": patch
---

Fixed the Markdown formatter keeping a link reference definition on the line right before a different kind of block. A blank line now separates them, including inside block quotes. With `proseWrap` set to `always` or `never`, the line after a definition inside a block quote no longer loses its `>`.

```diff
  [a]: b
+
  foo
```
