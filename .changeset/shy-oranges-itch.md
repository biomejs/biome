---
"@biomejs/biome": patch
---

Improved [`useConst`](https://biomejs.dev/linter/rules/use-const/) in Svelte components when Full Support is enabled. The rule now reports `let` declarations that neither the script nor the template reassigns. It no longer reports declarations initialized with `$props()`, `$derived()`, or `$derived.by()` in `.svelte.js` and `.svelte.ts` files.

```svelte
<script>
  let title = "Inventory"; // now reported
  let count = 0; // still valid, because the template reassigns it
</script>

<h1>{title}</h1>
<button onclick={() => count++}>{count}</button>
```
