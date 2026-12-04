---
"@biomejs/biome": patch
---

Fixed `--write` and the editor's fix-all action for Vue `v-for` directives with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). A fix that put a double quote inside a double-quoted value, such as turning ``v-for="c in `ab`"`` into `v-for="c in "ab""`, ended the value early and broke the template. Biome now leaves the expression unchanged when a fix would put the value's own quote inside it.
