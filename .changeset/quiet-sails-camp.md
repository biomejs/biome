---
"@biomejs/biome": patch
---

Improved code fixes applied in bulk, with `--write` in the CLI and the fix-all action in editors:

- Biome no longer fixes code that a `biome-ignore` comment covers, in Vue, Svelte, and Astro files when Full Support is enabled, and in code embedded in JavaScript and Markdown files.
- Rules that read the whole component, such as [`noUnusedImports`](https://biomejs.dev/linter/rules/no-unused-imports/) and [`useConst`](https://biomejs.dev/linter/rules/use-const/), now apply all their fixes in one run, in Vue, Svelte, and Astro files when Full Support is enabled.
- Biome now writes back the fixes of Vue directive values, such as `@click="let a = 1; alert(a)"`, when Full Support is enabled. It leaves a value unchanged, with all of its fixes, when one fix would put the value's own quote inside it, form a character reference such as `&quot;`, or remove the last `;` of an event handler.
