---
"@biomejs/biome": patch
---

Fixed parse errors on Svelte components that the Svelte compiler accepts, when Full Support is enabled:

- Each blocks without an item, such as `{#each items}...{/each}`, are now valid.
- A component is now TypeScript when its first `<script>` with a `lang` attribute has `lang="ts"`. Previously, a `<script>` without `lang` next to `<script module lang="ts">` was parsed as JavaScript.
- Directive names can now start with a store subscription, such as `$store` in `use:$store.action`.
