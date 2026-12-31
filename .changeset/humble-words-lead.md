---
"@biomejs/biome": patch
---

Fixed [#13935](https://github.com/biomejs/biome/issues/13935): [`noParameterAssign`](https://biomejs.dev/linter/rules/no-parameter-assign/) now reports reassignments to variables destructured from function parameters, such as `a = 1` in `function foo({ a }) { a = 1; }`. With `propertyAssignment: "deny"`, the rule also reports writes to properties of destructured parameters, such as `a.x = 1`, and updates such as `param.count++`.
