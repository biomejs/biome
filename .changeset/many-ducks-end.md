---
"@biomejs/biome": patch
---

Fixed [#13902](https://github.com/biomejs/biome/issues/13902): [`useStringStartsEndsWith`](https://biomejs.dev/linter/rules/use-string-starts-ends-with/) no longer reports a comparison when the position or length is stored in a variable that can change, such as the counter of a loop. The following code is now valid:

```ts
for (let index = 0; index < text.length; index++) {
  if (text.charAt(index) === "b") return index;
}
```
