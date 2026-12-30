---
"@biomejs/biome": patch
---

Fixed [#13930](https://github.com/biomejs/biome/issues/13930): the unsafe fix of [`noUselessCatch`](https://biomejs.dev/linter/rules/no-useless-catch/) no longer declares the same name twice.

```js
const name = text.trim();
try {
  const name = text.toUpperCase();
  console.log(name);
} catch (error) {
  throw error;
}
```
