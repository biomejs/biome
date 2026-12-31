---
"@biomejs/biome": patch
---

Fixed [#13903](https://github.com/biomejs/biome/issues/13903): the fix of [`useReactFunctionComponentDefinition`](https://biomejs.dev/linter/rules/use-react-function-component-definition/) no longer makes a component return `undefined` when the body of its arrow function starts on a later line than `=>` or `(`. The fix now keeps the parentheses around the body.

```diff
- const Greeting = () => (
+ function Greeting () { return (
    <p>Hello</p>
- );
+ ); }
```
