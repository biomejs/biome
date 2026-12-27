---
"@biomejs/biome": patch
---

Fixed Svelte `{#each}` parsing when a block has an index and a key but no `as`. Biome now parses `{#each items, i (i)}` instead of reporting a syntax error.
