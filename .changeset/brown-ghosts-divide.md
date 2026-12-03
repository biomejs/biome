---
"@biomejs/biome": patch
---

Aligned Svelte store subscriptions with the Svelte compiler, as part of [#13384](https://github.com/biomejs/biome/issues/13384). [`noUndeclaredVariables`](https://biomejs.dev/linter/rules/no-undeclared-variables/) now reports `$store` references inside `<script module>` and in `.svelte.js` and `.svelte.ts` files. Svelte supports store subscriptions only in the instance script and the template of a component.
