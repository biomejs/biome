---
"@biomejs/biome": patch
---

Fixed the CSS formatter to indent the continuation lines of a math expression that doesn't fit on one line:

```diff
 a {
   padding-bottom: calc(
     var(--footer-with-support-link-height) +
-    var(--header-height-new)
+      var(--header-height-new)
   );
 }
```
