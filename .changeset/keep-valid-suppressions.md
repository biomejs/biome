---
"@biomejs/biome": patch
---

Unused suppression fixes remove only comments reported by `suppressions/unused`. They preserve recognized suppressions for non-default rules only when the rule is neither enabled for the current analysis nor explicitly disabled in configuration. A comment is kept if it also contains a used, already-suppressed, invalid, inactive, or plugin-targeting suppression.
