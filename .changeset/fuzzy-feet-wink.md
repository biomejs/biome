---
"@biomejs/biome": patch
---

Added the nursery rule [`noUnsafeOperand`](https://biomejs.dev/linter/rules/no-unsafe-operand/), which reports values of type `any` in arithmetic, bitwise, and relational operations.

```ts
declare const price: any;
const total = price * 2;
```
