---
"@biomejs/biome": patch
---

Fixed [#13706](https://github.com/biomejs/biome/issues/13706): Stopped marking TypeScript getter signature return types as optional during local type inference, allowing `noFloatingPromises` to flag floating promises returned from getters on interfaces, type literals, and ambient declarations.
