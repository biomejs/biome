---
"@biomejs/biome": patch
---

Fixed [#13391](https://github.com/biomejs/biome/issues/13391). The [`noUnsafeReturn`](https://biomejs.dev/linter/rules/no-unsafe-return/) rule no longer reports a false positive when a typed `Map` is reset to an empty `new Map()`.
