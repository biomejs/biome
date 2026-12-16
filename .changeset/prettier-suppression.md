---
"@biomejs/biome": patch
---

Fixed the JavaScript formatter's handling of `biome-ignore format` comments to match Prettier. A suppression comment that ends its line after a `(` now moves before the `(` when the parenthesized node is the whole value of its position or starts a statement, and an end-of-line suppression comment after a property's `:` suppresses the property's value. A suppressed statement no longer keeps the whitespace before its `;`, and gets the `;` that protects it from ASI when semicolons are as needed.

```diff
- (
-   // biome-ignore format: reason
-   []
- ).forEach(  item  =>  item  );
+ // biome-ignore format: reason
+ [].forEach((item) => item);
```
