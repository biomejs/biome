---
"@biomejs/biome": patch
---

Fixed [#6810](https://github.com/biomejs/biome/issues/6810): improved type inference for values spread or destructured from iterables such as `Set`, `Map`, and `Iterable<T>`. Previously, these values had an unknown type, so type-aware rules such as [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/) missed them.

```ts
declare const pending: Set<Promise<void>>;
async function run() {
  const [first] = pending;
  first; // now reported by noFloatingPromises
}
```
