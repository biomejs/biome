---
"@biomejs/biome": patch
---

Fixed [#13756](https://github.com/biomejs/biome/issues/13756): [`noScriptUrl`](https://biomejs.dev/linter/rules/no-script-url/) now reports a `javascript:` href when the props object is passed to `React.createElement` through a variable bound directly to an object literal.

```js
const props = { href: "javascript:void(0)" };
React.createElement("a", props);
```

The rule now resolves that direct binding and checks the `href` the same way it does for inline props, matching ESLint's `no-script-url`. Reassigned variables, destructured bindings, imported values, and spread sources are not resolved. A later spread or `href` member suppresses the report because it can override the matched value.
