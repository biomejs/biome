---
"@biomejs/biome": patch
---

Fixed the formatting of Svelte and Astro expressions that start on a new line, such as `on:click={⏎ () => count++ }`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome left their code unformatted the first time and formatted it the second time.
