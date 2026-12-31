---
"@biomejs/biome": patch
---

Fixed [#11439](https://github.com/biomejs/biome/issues/11439): overload selection now compares the return type of a callback argument with the return type that each overload expects. [`noUnnecessaryConditions`](https://biomejs.dev/linter/rules/no-unnecessary-conditions/) no longer depends on the order of the overloads, and no longer reports this code:

```ts
declare function q(fn: () => 1): string;
declare function q(fn: () => 0): string | undefined;

export const a1 = q(() => 0)?.length;
```
