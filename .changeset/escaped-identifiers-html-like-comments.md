---
"@biomejs/biome": patch
---

Fixed parsing of the HTML-like comments `<!--` and `-->` in scripts. The formatter now prints identifiers that contain Unicode escapes by their unescaped name, as Prettier does:

```diff
-const \u0061b = 1;
+const ab = 1;
```
