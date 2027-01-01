---
"@biomejs/biome": patch
---

Fixed [#13847](https://github.com/biomejs/biome/issues/13847): the fix of [`useConsistentArrayType`](https://biomejs.dev/linter/rules/use-consistent-array-type/) no longer changes which array is readonly. It now adds parentheses where they are needed, so `ReadonlyArray<string>[]` and `Array<ReadonlyArray<string>>` both become `(readonly string[])[]` instead of `readonly string[][]`.
