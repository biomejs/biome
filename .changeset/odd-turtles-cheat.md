---
"@biomejs/biome": patch
---

Added the nursery rule [`useUrlCanParse`](https://biomejs.dev/linter/rules/use-url-can-parse/), which suggests `URL.canParse()` when a `try`/`catch` block only checks whether a URL is valid.

```js
function isValid(value) {
    try {
        new URL(value);
        return true;
    } catch {
        return false;
    }
}
```
