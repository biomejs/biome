---
"@biomejs/biome": patch
---

Fixed the parser's duplicate binding check when a declaration is nested in a default value of a destructuring pattern. Biome no longer reports a duplicate for names declared inside the default value, and it now reports duplicates that follow it:

```js
// No longer reported: `a` and `k` are declared in different scopes.
let [a = (() => { let a; })()] = [];
let [k = (k) => k] = [];
// Now reported: `b` is declared twice by the outer `let`.
let [b = function () { var c; }, b] = [];
```
