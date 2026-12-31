---
"@biomejs/biome": patch
---

Added the nursery rule [`noUnnecessaryTypeParameters`](https://biomejs.dev/linter/rules/no-unnecessary-type-parameters/). It reports type parameters used only once in a function, method, or class signature.

```ts
declare function log<T extends string>(message: T): void;
```
