---
"@biomejs/biome": patch
---

Fixed parsing of the HTML-like comments `<!--` and `-->` in scripts, and of `await` and `yield` identifiers followed by a line break. The parser now compares escaped identifiers by their unescaped name, so it reports `var \u0065val` in strict mode, `let l\u0065t`, and duplicate escaped bindings and labels, and it no longer reports an escaped label in `break` or `continue` as undefined. The formatter now prints identifiers that contain Unicode escapes by their unescaped name, as Prettier does:

```diff
-const \u0061b = 1;
+const ab = 1;
```
