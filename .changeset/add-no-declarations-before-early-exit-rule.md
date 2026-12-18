---
"@biomejs/biome": patch
---

Added the nursery rule [`noDeclarationsBeforeEarlyExit`](https://biomejs.dev/linter/rules/no-declarations-before-early-exit/), which reports `let` and `const` declarations placed before an early `return`, `throw`, `break`, `continue`, or `process.exit()` when the variable is only used after it.

```js
function greet(name) {
    const greeting = "Hello";
    if (!name) {
        return;
    }
    console.log(greeting, name);
}
```
