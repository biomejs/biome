---
"@biomejs/biome": patch
---

Fixed [#13518](https://github.com/biomejs/biome/issues/13518): the [`useRegexpExec`](https://biomejs.dev/linter/rules/use-regexp-exec/) rule now reports optional chaining calls to `match()` on nullable strings.
