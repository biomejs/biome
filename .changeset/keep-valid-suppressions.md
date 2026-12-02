---
"@biomejs/biome": patch
---

Unused suppression fixes remove only comments reported by `suppressions/unused`. They preserve recognized suppressions for non-default rules only when the rule is neither enabled for the current analysis nor explicitly disabled in configuration; suppressions for rules in either state are removed when reported unused.
