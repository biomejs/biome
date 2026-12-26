---
"@biomejs/biome": patch
---

Fixed [#13102](https://github.com/biomejs/biome/issues/13102): the `ci` command now respects the `NO_COLOR` environment variable and no longer forces colors when it runs outside a detected CI provider. GitHub Actions output and explicit `--colors` options are unchanged.
