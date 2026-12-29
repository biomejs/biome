---
"@biomejs/biome": patch
---

Fixed [#13825](https://github.com/biomejs/biome/issues/13825): Biome no longer replaces the configuration supplied with `--config-path` with the `biome.json` file in the same folder of a monorepo package. Nested configuration files in other folders still apply.
