---
"@biomejs/biome": patch
---

Fixed the `URL.pathname` case in [#13518](https://github.com/biomejs/biome/issues/13518). Biome now infers `URL.pathname` as a string, so [`useRegexpExec`](https://biomejs.dev/linter/rules/use-regexp-exec/) reports its `match()` calls with non-global regular expressions.
