---
"@biomejs/biome": patch
---

Fixed range and on-type formatting requests from editors for HTML, Markdown, and YAML files, and for Vue, Svelte, and Astro files when `html.experimentalFullSupportEnabled` is on, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome formats these files only as a whole, so the language server now answers these requests with no edits instead of reporting an internal error. Formatting the whole document is unchanged.
