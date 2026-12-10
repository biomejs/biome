---
"@biomejs/biome": patch
---

Fixed the JavaScript formatter's handling of operators, `yield` arguments, and the comments around them to match Prettier. For example, a breaking `yield` argument is wrapped in parentheses like a `return` argument, and `a < b > c` gets parentheses.

```diff
- a < b > c;
+ (a < b) > c;
```

The formatter also keeps the parentheses in `({}).x++` and `({}).x!++`, which it previously removed.
