---
"@biomejs/biome": patch
---

Changed the JavaScript formatter to match Prettier 3.10 in `for` statements without an update clause. The formatter no longer adds a space after the second semicolon, unless `javascript.formatter.delimiterSpacing` is enabled.

```diff
- for (let i = 0; i < length; ) {}
+ for (let i = 0; i < length;) {}
```
