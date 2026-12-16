---
"@biomejs/biome": patch
---

Fixed the JavaScript formatter's placement of comments before the `;` that ends a statement or class member to match Prettier. These comments now print after the `;`, and comments before an empty loop or `if` body stay before its `;`.

```diff
- a = b /* comment */;
+ a = b; /* comment */
```
