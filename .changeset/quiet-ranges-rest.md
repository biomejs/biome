---
"@biomejs/biome": patch
---

Fixed range and on-type formatting requests from editors for HTML, Markdown, and YAML files, and for Vue, Svelte, and Astro files when Full Support is enabled. Biome formats these files only as a whole, so the language server now answers these requests with no edits instead of reporting an internal error. Formatting the whole document is unchanged.
