---
"@biomejs/biome": patch
---

Fixed [#13957](https://github.com/biomejs/biome/issues/13957): the CSS formatter no longer hangs when [`formatWithErrors`](https://biomejs.dev/reference/configuration/#formatterformatwitherrors) is enabled and a comma-separated value contains a syntax error, such as `a { background: url("a.png", red; }`. Biome now keeps the invalid declaration as written and formats the rest of the file.
