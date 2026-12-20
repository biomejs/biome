---
"@biomejs/biome": minor
---

Added the `allowConditional` option to [`noSkippedTests`](https://biomejs.dev/linter/rules/no-skipped-tests/). When enabled, the rule allows a test to skip itself based on a condition, such as `test.skip(browserName === "firefox")` or `test.skip()` inside an `if` block.
