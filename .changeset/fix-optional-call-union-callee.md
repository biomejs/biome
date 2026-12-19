---
"@biomejs/biome": patch
---

Fixed [#11359](https://github.com/biomejs/biome/issues/11359): [`useAwaitThenable`](https://biomejs.dev/linter/rules/use-await-thenable/) no longer reports `await` on an optional call whose callee can be `undefined`, such as `await deps.hook?.()` when `hook?: () => Promise<void>`. Biome now infers the return type of the function as well as `undefined` for this call.
