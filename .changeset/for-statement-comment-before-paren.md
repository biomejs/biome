---
"@biomejs/biome": patch
---

Fixed a bug in the JavaScript formatter, where comments and spaces inside `for` statements were misplaced.

```diff
- for (a; b;) /* comment */ {}
+ for (a; b /* comment */;) {}
```
