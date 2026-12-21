---
"@biomejs/biome": patch
---

Fixed `--config-path` being overridden by auto-discovered `biome.json` files inside monorepos. When `--config-path` is specified, Biome no longer searches parent directories for a root configuration or loads nested configuration files, and treats the supplied file as the root configuration for that run even when it sets `"root": false`.
