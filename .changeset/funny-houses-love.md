---
"@biomejs/biome": patch
---

Fixed [#13928](https://github.com/biomejs/biome/issues/13928): [`useThrowNewError`](https://biomejs.dev/linter/rules/use-throw-new-error/) no longer reports calls where adding `new` breaks the code. The rule now ignores calls that use optional chaining, and calls to arrow functions, `async` functions, and generator functions declared in the same file.

The following code is now valid:

```js
const EmptyError = (text) => new Error(text);
throw EmptyError("No name");

throw errors?.EmptyError("No name");
```
