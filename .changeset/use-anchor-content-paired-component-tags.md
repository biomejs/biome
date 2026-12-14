---
"@biomejs/biome": patch
---

Fixed [#11872](https://github.com/biomejs/biome/issues/11872), a false positive in [`useAnchorContent`](https://biomejs.dev/linter/rules/use-anchor-content/) for Vue, Svelte, and Astro files with Full Support enabled. The rule now counts a visible custom component with an explicit closing tag as link content, so `<a><Icon></Icon></a>` passes just like `<a><Icon /></a>`.

In Astro, `Image` ignores its children, so the rule now accepts `<a><Image alt="Home"></Image></a>` and reports `<a><Image alt="">Home</Image></a>`.
