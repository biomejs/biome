---
"@biomejs/biome": patch
---

Changed the JavaScript formatter to match Prettier 3.10 for assignments used as computed keys. The formatter now wraps them in parentheses, except in property signatures of interfaces and type literals.

```diff
  class C {
-   [x = 0]: string;
+   [(x = 0)]: string;
  }
```
