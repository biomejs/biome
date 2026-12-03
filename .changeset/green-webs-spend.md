---
"@biomejs/biome": patch
---

Improved the support of Svelte await blocks, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome now parses and formats the pattern after `then` and `catch`, and reports the syntax that Svelte rejects there, such as `{:then value = fallback}`. Names declared by a destructuring pattern are visible only in their branch, so [`noUndeclaredVariables`](https://biomejs.dev/linter/rules/no-undeclared-variables/) now reports undeclared names used next to them.

```diff
-{#await promise then {data,items:[first]}}
+{#await promise then { data, items: [first] }}
```
