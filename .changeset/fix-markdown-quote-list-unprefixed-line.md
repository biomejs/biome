---
"@biomejs/biome": patch
---

Fixed the Markdown parser placing a line without a `>` prefix inside a list item in a block quote. Such a line now closes the block quote, unless it continues a paragraph. For example, the heading below now follows the block quote instead of being part of the list item.

```md
> - a
  # b
```
