---
"@biomejs/biome": patch
---

Fixed [#13412](https://github.com/biomejs/biome/issues/13412): generic methods with optional or nullable callback parameters returning `T | PromiseLike<T>` (such as `Promise` subclass `.catch()` signatures) now infer the callback return type instead of falling back to the type parameter default, preventing false positives in [`noUnnecessaryConditions`](https://biomejs.dev/linter/rules/no-unnecessary-conditions/).
