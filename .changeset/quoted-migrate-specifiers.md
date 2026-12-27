---
"@biomejs/biome": patch
---

Fixed `biome migrate eslint` and `biome migrate stylelint` failing to load `extends` entries that contain a single quote. Biome now passes these entries to Node.js as data instead of evaluating them as JavaScript.
