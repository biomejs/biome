---
"@biomejs/biome": patch
---

Fixed [#12996](https://github.com/biomejs/biome/issues/12996): the [`noPrecisionLoss`](https://biomejs.dev/linter/rules/no-precision-loss/) rule no longer reports exact decimal literals solely for having more than 17 significant digits, such as `9223372036854775808` and `18446744073709551616`. Literals with more than 100 significant digits are still reported.
