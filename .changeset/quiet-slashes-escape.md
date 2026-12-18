---
"@biomejs/biome": patch
---

Fixed `noNonoctalDecimalEscape` not reporting `\8` and `\9` escapes when the string literal contained an odd number of `/` characters, because a slash was mistaken for a regular expression delimiter.
