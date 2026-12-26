---
"@biomejs/biome": patch
---

Fixed the formatting of comments around function parameters, arrows (`=>`), getter parentheses, IIFE callees and method signatures, which Biome moved or printed as invalid code. Arrow functions passed as the last call argument are now hugged in more cases, matching Prettier.

```diff
- const f = (a) /* b */
- /* c */ => a;
+ const f = (a) /* b */ /* c */ => a;
```
