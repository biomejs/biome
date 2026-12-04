---
"@biomejs/biome": patch
---

Added the nursery rule [`noExcessiveNestedCalls`](https://biomejs.dev/linter/rules/no-excessive-nested-calls/), which reports calls nested too deeply inside the arguments of other calls. The `max` option sets the allowed depth, which defaults to `3`.

```js
foo(bar(baz(qux()))); // `qux()` is reported
```
