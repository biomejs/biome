---
"@biomejs/biome": patch
---

Added the nursery lint rule [`noUnsafeCall`](https://biomejs.dev/linter/rules/no-unsafe-call/). It reports calls, constructor invocations, and tagged templates whose target is typed as `any` or the built-in `Function` type.

```ts
const callback = JSON.parse(rawData);
callback();
```
