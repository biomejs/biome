---
"@biomejs/biome": patch
---

Fixed the formatting of classes, interfaces, and TypeScript declarations to match Prettier, including their `extends` and `implements` clauses, quoted class property names, and comments before the body of an enum or namespace. Instantiation expressions are now parenthesized like Prettier, which fixes invalid output:

```diff
- export default class {}<T>;
+ export default (class {}<T>);
```
