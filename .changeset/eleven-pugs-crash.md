---
"@biomejs/biome": patch
---

Improved name resolution in Svelte components, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Names declared by `{#each}`, `{#snippet}`, `{#await}`, and `{@const}` are now visible only inside their block, so a script binding that such a name shadows is no longer considered used by [`noUnusedVariables`](https://biomejs.dev/linter/rules/no-unused-variables/) and [`noUnusedImports`](https://biomejs.dev/linter/rules/no-unused-imports/). In components that use legacy syntax, such as `$:` or `export let`, these rules and [`noUndeclaredVariables`](https://biomejs.dev/linter/rules/no-undeclared-variables/) no longer report anything.

The import `item` is now reported as unused:

```svelte
<script>
  import item from "./item.js";
  let items = [];
</script>

{#each items as item}{item}{/each}
```
