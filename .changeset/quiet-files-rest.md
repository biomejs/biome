---
"@biomejs/js-api": patch
---

Fixed [#7814](https://github.com/biomejs/biome/issues/7814): `formatContent()` and `lintContent()` ignored the configuration that disables the formatter, the linter, or assist. They now skip a disabled feature, and return the content unchanged when nothing is left to run. As in the CLI, the HTML formatter runs only when `html.formatter.enabled` is `true`, and protected files such as `package-lock.json` are never processed.
