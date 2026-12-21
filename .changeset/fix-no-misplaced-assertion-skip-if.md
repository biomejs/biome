---
"@biomejs/biome": patch
---

Fixed [#13818](https://github.com/biomejs/biome/issues/13818): [`noMisplacedAssertion`](https://biomejs.dev/linter/rules/no-misplaced-assertion/) no longer reports assertions inside Vitest's conditional tests `it.skipIf(condition)(...)` and `test.runIf(condition)(...)`.
