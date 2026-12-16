---
"@biomejs/biome": patch
---

Removed the nursery rule `noArrayForEach`, in favor of the existing rule [`noForEach`](https://biomejs.dev/linter/rules/no-for-each/). Run `biome migrate --write` to replace `noArrayForEach` with `noForEach` in your configuration.
