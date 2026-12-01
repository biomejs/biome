---
"@biomejs/biome": patch
---

Fixed [#12991](https://github.com/biomejs/biome/issues/12991): the CSS parser no longer panics on a stray `)` in an `@layer` prelude, such as `@layer)` or `@layer a b){}`. It now reports a parse error and recovers.
