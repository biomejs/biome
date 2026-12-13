---
"@biomejs/biome": patch
---

Fixed a false positive of [`noDuplicateAttributes`](https://biomejs.dev/linter/rules/no-duplicate-attributes/) in Svelte components when Full Support is enabled. The rule reported an element with several `on:` directives for the same event, which Svelte allows. The following code is now valid:

```svelte
<button on:click={save} on:click={close}>Save</button>
```
