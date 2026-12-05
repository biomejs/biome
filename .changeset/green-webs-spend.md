---
"@biomejs/biome": patch
---

Improved the support of Svelte `{#await}` blocks when Full Support is enabled. Biome now parses and formats destructuring patterns after `then` and `catch`, and reports the patterns that Svelte rejects, such as `{:then value = fallback}`.

```diff
-{#await promise then {data,items:[first]}}
+{#await promise then { data, items: [first] }}
```
