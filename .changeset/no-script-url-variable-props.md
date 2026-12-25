---
"@biomejs/biome": patch
---

Fixed [`noScriptUrl`](https://biomejs.dev/linter/rules/no-script-url/) missing a `javascript:` href when the props object is passed to `React.createElement` through a variable bound directly to an object literal.

```js
const props = { href: "javascript:void(0)" };
React.createElement("a", props);
```

The rule now resolves that direct binding and checks the `href` the same way it does for inline props, matching ESLint's `no-script-url`. Reassigned variables, destructured bindings, imported values, and spreads are not resolved.
