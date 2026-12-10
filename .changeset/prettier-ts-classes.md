---
"@biomejs/biome": patch
---

Fixed the formatting of classes and TypeScript declarations to match Prettier. Biome keeps the quotes of TypeScript class property names, parses `static static` as a field named `static`, and moves a comment before the `{` of an enum, namespace or module into its body.

```diff
- enum E { // comment
+ enum E {
+   // comment
    A,
  }
```
