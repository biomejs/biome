---
"@biomejs/biome": patch
---

Fixed a bug where the editor kept using the options of a section that was removed from the configuration file. For example, after removing `formatter` from `biome.json`, Biome now formats files with the default options without restarting the editor.
