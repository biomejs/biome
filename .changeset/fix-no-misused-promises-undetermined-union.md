---
"@biomejs/biome": patch
---

Fixed [#13761](https://github.com/biomejs/biome/issues/13761): [`noMisusedPromises`](https://biomejs.dev/linter/rules/no-misused-promises/) no longer reports a value of a union type with a member that can't be determined, such as React's `ReactNode`, when the value is checked again after an earlier check narrowed it.
