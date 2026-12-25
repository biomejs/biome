---
"@biomejs/biome": patch
---

Fixed [#13368](https://github.com/biomejs/biome/issues/13368): parser options, such as `css.parser.tailwindDirectives`, are applied again when the configuration file is outside the working directory. This affected the user configuration directory, `BIOME_CONFIG_PATH`, and `--config-path` with an absolute path.
