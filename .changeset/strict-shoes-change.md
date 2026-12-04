---
"@biomejs/biome": patch
---

Fixed `--write` and the editor's fix-all action for Vue, Svelte, and Astro components with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Once one fix changed a script, Biome stopped applying the fixes of rules that look at the whole component, such as [`noUnusedImports`](https://biomejs.dev/linter/rules/no-unused-imports/) and [`useConst`](https://biomejs.dev/linter/rules/use-const/), so a second run was needed to apply them. Biome now applies them in the same run.
