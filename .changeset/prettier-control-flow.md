---
"@biomejs/biome": patch
---

Fixed the JavaScript formatter's handling of `if`, `else`, loop, `with` and `switch` statements to match Prettier. Comments between a statement's head and its body now stay there instead of moving into the block, and comments before `else` and in an empty `switch` stay in place. A negated logical condition hugs the parentheses, and `in` expressions in `for` heads are parenthesized like Prettier does.

```diff
- if (a) {
-   /* comment */ b();
- }
+ if (a) /* comment */ {
+   b();
+ }
```
