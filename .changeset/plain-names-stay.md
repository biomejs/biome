---
"@biomejs/biome": patch
---

Fixed the formatting of Svelte attributes such as `0={0}` and `true={true}`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome wrote them as the shorthands `{0}` and `{true}`, which Svelte rejects because a shorthand must be an identifier that isn't a reserved word.
