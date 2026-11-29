---
"@biomejs/biome": patch
---

Added the new nursery rule [`usePromiseParamNames`](https://biomejs.dev/linter/rules/use-promise-param-names/). It requires the parameters of the function passed to `new Promise()` to be named `resolve` and `reject`, in this order. A leading underscore, such as `_reject`, is allowed. The `resolveNames` and `rejectNames` options set other allowed names.

```js
new Promise((reject, resolve) => {});
```
