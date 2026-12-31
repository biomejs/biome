---
"@biomejs/biome": patch
---

Fixed [#13921](https://github.com/biomejs/biome/issues/13921): [`noConditionalExpect`](https://biomejs.dev/linter/rules/no-conditional-expect/) now reports an `expect()` call inside a function that is nested in a condition of a test. The following code is now reported:

```js
test("loads the items", () => {
  if (ready) {
    [1, 2].forEach((n) => {
      expect(load(n)).toBe(n);
    });
  }
});
```
