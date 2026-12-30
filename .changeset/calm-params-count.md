---
"@biomejs/biome": patch
---

Fixed [#13936](https://github.com/biomejs/biome/issues/13936): [`noParameterAssign`](https://biomejs.dev/linter/rules/no-parameter-assign/) with `propertyAssignment` set to `"deny"` no longer reports the same assignment more than once when the statement also reads the parameter.

The following code is now reported once instead of twice:

```js
function f(param) {
  param.count = param.count + 1;
}
```
