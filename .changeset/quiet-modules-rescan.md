---
"@biomejs/biome": patch
---

Improved the performance of repeated project scans with `--use-server` by keeping the module information of unchanged JavaScript, TypeScript, CSS and HTML files, including Vue, Svelte and Astro files.
