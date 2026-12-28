---
"@biomejs/biome": patch
---

Fixed [#13830](https://github.com/biomejs/biome/issues/13830): [`useExplicitType`](https://biomejs.dev/linter/rules/use-explicit-type/) no longer reports a type assertion that is wrapped in `satisfies`. The rule now accepts `as const satisfies T` wherever it accepts `as const`. An arrow function that returns a parenthesized `as const` assertion, such as `() => (x as const)`, is no longer reported either. A `satisfies` expression without a type assertion is still reported.

```ts
// No longer reported
export const options = { retries: 2 } as const satisfies Options;
const createOptions = () => ({ retries: 2 }) as const satisfies Options;
```
