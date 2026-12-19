---
"@biomejs/biome": patch
---

Fixed [#11935](https://github.com/biomejs/biome/issues/11935): [`noUselessLoneBlockStatements`](https://biomejs.dev/linter/rules/no-useless-lone-block-statements/) no longer reports blocks that contain a function declaration when the block is in strict mode code, such as a script with a `"use strict"` directive or a class body, where the function is scoped to the block.
