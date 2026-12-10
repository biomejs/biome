---
"@biomejs/biome": patch
---

Fixed the formatting of classes and TypeScript declarations to match Prettier. Biome keeps the quotes of TypeScript class property names, parses `static static` as a field named `static`, and moves a comment before the `{` of an enum, namespace or module into its body. It also parenthesizes instantiation expressions like Prettier, which fixes invalid output such as `export default class {}<T>`.

```diff
- enum E { // comment
+ enum E {
+   // comment
    A,
  }
```

```diff
- x = y + make<T>;
- export default class {}<T>;
+ x = y + (make<T>);
+ export default (class {}<T>);
```
