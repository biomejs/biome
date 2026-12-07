---
"@biomejs/biome": patch
---

Fixed the formatting of a type aliases. Now the alias is formatted on multiple lines only if it doesn't fit the `lineWidth`.

```diff
  type Browser =
-   | "chromium"
-   | "webkit"
-   | "firefox"
-   | "chromium-msedge"
-   | "chromium-chrome";
+   "chromium" | "webkit" | "firefox" | "chromium-msedge" | "chromium-chrome";
```
