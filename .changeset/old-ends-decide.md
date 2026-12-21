---
"@biomejs/biome": patch
---

Improved type inference for mapped types such as Vitest's `Promisify<T>`, which is part of [#6821](https://github.com/biomejs/biome/issues/6821). Mapped types over interfaces, conditional types inside mapped types, and calls through conditional types or object and function intersections are now resolved, so [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/) reports more unhandled promises.

```ts
type Promisify<O> = {
  [K in keyof O]: O[K] extends (...args: infer A) => infer R
    ? Promisify<O[K]> & ((...args: A) => Promise<R>)
    : O[K];
};
interface Assertion {
  toBeVisible(): void;
}
declare const assertion: Promisify<Assertion>;
assertion.toBeVisible(); // now reported by noFloatingPromises
```
