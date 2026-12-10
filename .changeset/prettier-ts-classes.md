---
"@biomejs/biome": patch
---

Fixed the formatting of classes, interfaces, and TypeScript declarations to match Prettier. The `extends` and `implements` clauses break like Prettier's, and a sole heritage type keeps its type arguments on the same line. Biome also keeps the quotes of TypeScript class property names, parses `static static` as a field named `static`, moves a comment before the `{` of an enum, namespace, or module into its body, and parenthesizes instantiation expressions like Prettier, which fixes invalid output such as `export default class {}<T>`.

```diff
- interface CommentBox
-   extends React.Component<{ url: string; pollInterval: number }, CommentData> {}
+ interface CommentBox extends React.Component<
+   { url: string; pollInterval: number },
+   CommentData
+ > {}
```

```diff
- x = y + make<T>;
- export default class {}<T>;
+ x = y + (make<T>);
+ export default (class {}<T>);
```
