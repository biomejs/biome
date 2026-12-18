---
"@biomejs/biome": patch
---

Fixed [`noUndeclaredVariables`](https://biomejs.dev/linter/rules/no-undeclared-variables/) for Svelte store subscriptions. The rule now reports a `$store` reference in `<script module>` and in `.svelte.js` and `.svelte.ts` files, because Svelte allows store subscriptions only in the instance script and the template of a component:

```svelte
<script module>
  import { writable } from "svelte/store";
  export const count = writable(0);
  export const read = () => $count; // now reported
</script>
```
