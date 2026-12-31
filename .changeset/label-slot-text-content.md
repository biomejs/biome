---
"@biomejs/biome": patch
---

Fixed [`noLabelWithoutControl`](https://biomejs.dev/linter/rules/no-label-without-control/) reporting labels whose text comes from a `<slot>` in Vue, Svelte, and Astro files. The rule now accepts `<label for="name"><slot /></label>`, and still reports a slot hidden with `aria-hidden="true"`.
