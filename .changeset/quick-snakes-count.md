---
"@biomejs/biome": patch
---

Fixed `biome check` reporting formatting diagnostics for files inside a folder excluded by `formatter.includes`, such as `"!**/folder"`. Biome now matches the folders of a file against the `includes` of the formatter, linter, and assist, so these files are no longer formatted when other features still process them.
