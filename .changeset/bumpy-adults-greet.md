---
"@biomejs/js-api": patch
---

Fixed [#7814](https://github.com/biomejs/biome/issues/7814). `formatContent()` and `lintContent()` now return the original content and no diagnostics when the corresponding tool is disabled globally or for the file's language.
