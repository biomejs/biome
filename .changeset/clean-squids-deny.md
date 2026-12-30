---
"@biomejs/biome": patch
---

Fixed [#13922](https://github.com/biomejs/biome/issues/13922): [`noMisplacedAssertion`](https://biomejs.dev/linter/rules/no-misplaced-assertion/) no longer reports assertions inside a test declared with a function that `test.extend()` or `it.extend()` created in the same file.

```js
import { expect, test } from "vitest";

const withTotal = test.extend({ total: 3 });

withTotal("adds up", ({ total }) => {
  expect(total).toBe(3);
});
```
