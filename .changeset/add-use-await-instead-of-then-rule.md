---
"@biomejs/biome": patch
---

Added the nursery rule [`useAwaitInsteadOfThen`](https://biomejs.dev/linter/rules/use-await-instead-of-then/), which reports `.then()`, `.catch()`, and `.finally()` calls inside functions and suggests using `await` instead.

```js
function example() {
    return myPromise.then(doSomethingSync);
}
```
