---
"@biomejs/biome": patch
---

Fixed the formatting of a type alias whose union type does not fit on the declaration line. Like Prettier 3.9 and later, the formatter now moves the whole union to the next indented line when it fits there, and only breaks every member onto its own `|` line when it does not.

```diff
  type Browser =
-   | "chromium"
-   | "webkit"
-   | "firefox"
-   | "chromium-msedge"
-   | "chromium-chrome";
+   "chromium" | "webkit" | "firefox" | "chromium-msedge" | "chromium-chrome";
```
