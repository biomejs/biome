---
"@biomejs/biome": patch
---

Fixed the JavaScript formatter dropping the `;` of a class property before an empty member when `semicolons` is `asNeeded` and the next member needs it, which changed the meaning of the code.

```diff
  class A {
-   a = 1
+   a = 1;
    [b] = 2
  }
```
