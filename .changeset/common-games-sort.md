---
"@biomejs/biome": patch
---

Fixed [#13416](https://github.com/biomejs/biome/issues/13416): the language server no longer rescans the project when an editor reports changes to configuration or ignore files inside folders that are force-ignored with `!!`.
