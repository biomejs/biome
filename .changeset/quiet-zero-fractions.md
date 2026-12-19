---
"@biomejs/biome": patch
---

Fixed [`noApproximativeNumericConstant`](https://biomejs.dev/linter/rules/no-approximative-numeric-constant/) reporting numbers whose fractional part only contains zeros, such as `3.000`, as approximations of constants like `Math.PI`. Trailing zeros no longer count as significant digits.
