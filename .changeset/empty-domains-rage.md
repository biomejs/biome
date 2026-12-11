---
"@biomejs/biome": patch
---

Fixed a rare panic in `biome rage --linter` when the configuration enabled a linter domain that has no rules.
