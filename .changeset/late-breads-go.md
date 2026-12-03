---
"@biomejs/biome": patch
---

Fixed parse errors on Svelte components that the Svelte compiler accepts, as part of [#13384](https://github.com/biomejs/biome/issues/13384):

- Each blocks without an item, such as `{#each items}...{/each}`, are now valid.
- A component is now TypeScript in all of its top-level scripts and its template when its first `<script>` with a `lang` attribute has `lang="ts"`, even if that script is empty. Previously, a `<script>` without `lang` next to `<script module lang="ts">` was parsed as JavaScript.
- Directive names can now start with a store subscription, such as `$store` in `use:$store.action`.
