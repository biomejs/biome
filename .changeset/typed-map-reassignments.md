---
"@biomejs/biome": patch
---

Fixed [#13391](https://github.com/biomejs/biome/issues/13391). The [`noUnsafeReturn`](https://biomejs.dev/linter/rules/no-unsafe-return/) rule no longer reports a false positive when a typed generic instance is reassigned using the same constructor without arguments or explicit type arguments.
