---
"@biomejs/biome": patch
---

Fixed [#13927](https://github.com/biomejs/biome/issues/13927): The fix for [`useDateNow`](https://biomejs.dev/linter/rules/use-date-now/) now keeps the `BigInt()` call around `new Date()`.
```diff
- BigInt(new Date());
+ BigInt(Date.now());
```
