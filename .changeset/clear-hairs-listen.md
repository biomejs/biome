---
"@biomejs/biome": patch
---

Fixed [#13511](https://github.com/biomejs/biome/issues/13511): Biome no longer skips indexing a project located inside a directory that the scanner ignores by default. These are meant to be places where the scanner should not look for files, but if a project is explicitly located inside one, it should still be indexed.
