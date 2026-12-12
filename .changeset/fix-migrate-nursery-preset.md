---
"@biomejs/biome": patch
---

Fixed [#12885](https://github.com/biomejs/biome/issues/12885): `biome migrate` now removes the `preset` and `recommended` options from the `linter.rules.nursery` group. Presets don't apply to nursery rules, so these options have no effect, and the configuration schema doesn't accept them.
