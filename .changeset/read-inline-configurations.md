---
"@biomejs/biome": patch
---

Fixed the `inlineConfig` editor setting and the JavaScript API rejecting or misreading some options that work in `biome.json`: `stableResult: true` in [`useExhaustiveDependencies`](https://biomejs.dev/linter/rules/use-exhaustive-dependencies/), and `":BLANK_LINE:"` in [`organizeImports`](https://biomejs.dev/assist/actions/organize-imports/).
