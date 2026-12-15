---
"@biomejs/biome": patch
---

Added the nursery rule [`noMisleadingLineBreaks`](https://biomejs.dev/linter/rules/no-misleading-line-breaks/), which reports line breaks that look like the end of a statement but aren't.

```js
const foo = bar
(1 || 2).baz(); // calls `bar` as a function
```
