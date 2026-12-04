---
"@biomejs/biome": patch
---

Fixed a false positive of [`noDuplicateAttributes`](https://biomejs.dev/linter/rules/no-duplicate-attributes/) in Svelte components, as part of [#13384](https://github.com/biomejs/biome/issues/13384). The rule reported an element with several `on:` directives for the same event, which Svelte allows. The following code is now valid:

```svelte
<button on:click={save} on:click={close}>Save</button>
```
