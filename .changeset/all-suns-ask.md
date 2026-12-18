---
"@biomejs/biome": patch
---

Added the nursery rule [`noMismatchedArraySpreadFallback`](https://biomejs.dev/linter/rules/no-mismatched-array-spread-fallback/). It reports conditional array spreads such as `[...(enabled ? [item] : "")]` and suggests using `[]` to match the other branch.
