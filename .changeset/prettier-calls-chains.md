---
"@biomejs/biome": patch
---

Fixed the formatting of calls and member chains to match Prettier, including module calls with a single string argument, test calls, non-null assertions in chains, and comments between a callee and its arguments. For example, the string argument of `require.resolve(...)` or `import(...)` is no longer broken onto its own line. The parser now accepts a trailing comma after the attributes of an `import()` type, as in `type A = typeof import("a.json", { with: { type: "json" }, })`.

```diff
- const path = require.resolve(
-   "some-very-long-module-name/with/a/deeply/nested/path/index.js",
- );
+ const path =
+   require.resolve("some-very-long-module-name/with/a/deeply/nested/path/index.js");
```
