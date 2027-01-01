---
"@biomejs/biome": patch
---

Fixed [#13951](https://github.com/biomejs/biome/issues/13951): Avoid panicking in the HTML/Vue parser when parsing argument-less `@="..."` (`v-on`) and `#="..."` (`v-slot`) directive shorthands.
