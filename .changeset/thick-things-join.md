---
"@biomejs/biome": patch
---

Fixed `--write` and the editor's fix-all action for Vue directive values with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome counted the fixes of a value such as `@click="let a = 1; alert(a)"` as applied but left the value unchanged. Biome now writes these fixes back. When a fix would put the value's own quote inside it, Biome leaves the value unchanged.
