---
"@biomejs/biome": patch
---

Fixed [#13962](https://github.com/biomejs/biome/issues/13962): [`noUnsafePlusOperands`](https://biomejs.dev/linter/rules/no-unsafe-plus-operands/) now reports objects, functions, class instances, `symbol` values, and `never` values that are used with `+`. Previously, the rule only reported them with `+=`. The rule now also reports arrays and built-in objects such as `Map`, `Set`, and `Promise` with both operators, and it no longer reports a `RegExp` value with `+=`.

The rule now reports the following code:

```ts
function describe(order: { id: number }): string {
  return "Order: " + order;
}
```
