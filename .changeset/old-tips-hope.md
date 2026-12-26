---
"@biomejs/biome": patch
---

Added the [`noUselessTypeArguments`](https://biomejs.dev/linter/rules/no-useless-type-arguments/) nursery rule. It reports the last TypeScript type argument when it repeats the default for that parameter.

```ts
function create<T = number>() {}
create<number>();
```
