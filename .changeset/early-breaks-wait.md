---
"@biomejs/biome": patch
---

When Full Support is enabled, fixed the formatting of Svelte and Astro expressions that start on a new line, such as `on:click={⏎ () => count++ }`. Biome left their code unformatted the first time and formatted it the second time.
