---
"@biomejs/biome": patch
---

Added the nursery rule [`useRegexIgnoreCase`](https://biomejs.dev/linter/rules/use-regex-ignore-case/), which reports regular expressions that the `i` flag can simplify without changing the text they match. The rule is recommended.

```js
const letters = /[a-zA-Z]/; // use `/[a-z]/i` instead
```
