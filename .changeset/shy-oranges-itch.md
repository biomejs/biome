---
"@biomejs/biome": patch
---

Extended [`useConst`](https://biomejs.dev/linter/rules/use-const/) to Svelte components, as part of [#13384](https://github.com/biomejs/biome/issues/13384). The rule now reports `let` declarations that neither the script nor the template reassigns. It doesn't report declarations initialized with `$props()`, `$derived()`, or `$derived.by()`, which it previously reported in `.svelte.js` and `.svelte.ts` files.

```svelte
<script>
  let title = "Inventory"; // now reported
  let count = 0; // still valid, because the template reassigns it
</script>

<h1>{title}</h1>
<button onclick={() => count++}>{count}</button>
```
