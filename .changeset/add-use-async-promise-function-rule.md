---
"@biomejs/biome": patch
---

Added the nursery rule [`useAsyncPromiseFunction`](https://biomejs.dev/linter/rules/use-async-promise-function/), which requires functions that return a Promise to be `async`. It requires type information.

```ts
// Reported: returns a Promise, but isn't `async`.
const load = () => Promise.resolve("value");
```
