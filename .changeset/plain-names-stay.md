---
"@biomejs/biome": patch
---

When Full Support is enabled, fixed the formatting of Svelte attributes such as `0={0}` and `true={true}`. Biome wrote them as the shorthands `{0}` and `{true}`, which Svelte rejects because a shorthand must be an identifier that isn't a reserved word.
