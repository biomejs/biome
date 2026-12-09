---
"@biomejs/biome": patch
---

Fixed the parser's duplicate binding check when a function or declaration is nested in a default value or computed key of a destructuring pattern. Biome no longer reports a duplicate for names declared inside them, and it now reports duplicates that follow them:

```js
// No longer reported: `a` and `k` are declared in different scopes.
let [a = (() => { let a; })()] = [];
let [k = (k) => k] = [];
// Now reported: `b` is declared twice by the outer `let`.
let [b = function () { var c; }, b] = [];
```
