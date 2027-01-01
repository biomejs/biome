---
"@biomejs/biome": patch
---

Fixed [#13918](https://github.com/biomejs/biome/issues/13918): [`noScssDeprecatedColorFunctions`](https://biomejs.dev/linter/rules/no-scss-deprecated-color-functions/) now checks `@return` statements. Previously, cases such as `@return red($color);` and `@return color.alpha($color) * 0.5;` were not reported.
