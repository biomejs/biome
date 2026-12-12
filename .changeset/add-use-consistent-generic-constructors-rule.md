---
"@biomejs/biome": patch
---

Added the nursery rule [`useConsistentGenericConstructors`](https://biomejs.dev/linter/rules/use-consistent-generic-constructors/), which requires the type arguments of a constructor call to be written in one place: on the constructor call (default) or on the type annotation.

```ts
const map: Map<string, number> = new Map();
```
