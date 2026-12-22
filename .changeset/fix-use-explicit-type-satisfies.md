---
"@biomejs/biome": patch
---

Fixed [#13830](https://github.com/biomejs/biome/issues/13830): [`useExplicitType`](https://biomejs.dev/linter/rules/use-explicit-type/) now unwraps `satisfies` expressions so `as const satisfies T` and trivially inferrable `satisfies` initializers are no longer flagged.
