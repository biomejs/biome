---
"@biomejs/biome": patch
---

Fixed [#13563](https://github.com/biomejs/biome/issues/13563): Applying the unsafe fix of [`noConsole`](https://biomejs.dev/linter/rules/no-console/) no longer hangs when a `console` call is used as a value, such as in a variable declaration, a function argument, or a ternary. The rule still reports these calls, but doesn't offer a fix for them.

```js
const result = ok && console.log("x");
```
