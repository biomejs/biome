---
"@biomejs/biome": patch
---

Fixed [#13760](https://github.com/biomejs/biome/issues/13760): Return statements inside object and class methods, constructors, getters and setters are no longer counted as returns of the enclosing function. This fixes false positives in `noMisusedPromises`.
