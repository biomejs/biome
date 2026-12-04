---
"@biomejs/biome": patch
---

Fixed `--write` and the editor's fix-all action for Vue, Svelte, and Astro components with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). A `biome-ignore` comment in the template hid the diagnostics of the expressions it covers, but Biome still applied their fixes and then reported the comment as unused. Biome now leaves the ignored code unchanged:

```svelte
<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->
<p>{`text`}</p>
```
