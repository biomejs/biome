---
"@biomejs/biome": patch
---

Fixed comments between the last clause of a `for` statement and its closing parenthesis. The JavaScript formatter no longer moves them after the closing parenthesis, and it now formats an own-line comment in that position the same way on every run.

```diff
- for (a; b;) /* comment */ {}
+ for (a; b /* comment */;) {}
```
