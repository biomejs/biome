---
"@biomejs/biome": patch
---

Fixed [#13964](https://github.com/biomejs/biome/issues/13964): [`noConditionalExpect`](https://biomejs.dev/linter/rules/no-conditional-expect/) now reports `expect()` calls inside `.catch()` callbacks and the rejection handler passed to `.then()`.
