---
"@biomejs/biome": patch
---

Added the nursery rule [`noUnsafeMemberAccess`](https://biomejs.dev/linter/rules/no-unsafe-member-access/), which reports property accesses on values typed as `any`, and computed accesses whose key is typed as `any`.

```ts
declare const value: any;
value.name;
```
