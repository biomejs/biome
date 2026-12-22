---
"@biomejs/biome": patch
---

Added the nursery lint rule [`noUnsafeCall`](https://biomejs.dev/linter/rules/no-unsafe-call/). It reports calls, constructor invocations, and tagged templates whose target is typed as `any` or inherits the built-in `Function` type without a specific signature for that invocation.

```ts
const callback = JSON.parse(rawData);
callback();
```
