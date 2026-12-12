---
"@biomejs/biome": patch
---

Improved project scans when Git ignore files are enabled. Biome skips ignored directories when looking for nested ignore files and reuses the loaded rules when indexing files.

