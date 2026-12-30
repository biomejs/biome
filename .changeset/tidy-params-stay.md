---
"@biomejs/biome": patch
---

Fixed [#13935](https://github.com/biomejs/biome/issues/13935): [`noParameterAssign`](https://biomejs.dev/linter/rules/no-parameter-assign/) now checks destructured parameters. With `propertyAssignment` set to `"deny"`, it also reports assignments to their properties.

The following code is now reported as invalid:

```js
function f({ param }) {
  param = 13;
}
```
