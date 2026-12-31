---
"@biomejs/biome": patch
---

Fixed a bug where the YAML parser rejected tabs used as separation inside a top-level flow collection (JSON-in-YAML). Block-context tab indentation is still an error.
