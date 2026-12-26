---
"@biomejs/biome": patch
---

Changed the JavaScript formatter to match Prettier 3.10 for comma (sequence) expressions. The formatter now wraps sequences used as statements in parentheses, and keeps the parentheses around a sequence nested in another sequence, such as `(a, b), c`.

```diff
- (a = 1), b();
+ ((a = 1), b());
- a, b, c; // input: (a, b), c;
+ ((a, b), c);
```
