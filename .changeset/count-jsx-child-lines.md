---
"@biomejs/biome": patch
---

Fixed [#13980](https://github.com/biomejs/biome/issues/13980): [`noExcessiveLinesPerFunction`](https://biomejs.dev/linter/rules/no-excessive-lines-per-function/) now counts lines between JSX children and respects `skipBlankLines` for blank lines in JSX text.
