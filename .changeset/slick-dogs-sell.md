---
"@biomejs/biome": patch
---

Fixed a bug that could strip markup from Vue, Svelte and Astro files with uppercase or mixed-case extensions during formatting or automatic fixes. Biome also respects the CommonJS package type for files with a mixed-case or uppercase `.js` extension.
