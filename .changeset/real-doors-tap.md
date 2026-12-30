---
"@biomejs/biome": patch
---

Fixed [#13920](https://github.com/biomejs/biome/issues/13920): [`useExpect`](https://biomejs.dev/linter/rules/use-expect/) and [`noSkippedTests`](https://biomejs.dev/linter/rules/no-skipped-tests/) now check tests that are written with `.each` or `.for`. The following tests are now reported:

```js
// useExpect
test.each([1, 2])("each %i", (n) => {
  load(n);
});

// noSkippedTests
test.skip.each([1, 2])("skipped each %i", (n) => {
  expect(load(n)).toBe(n);
});
```
