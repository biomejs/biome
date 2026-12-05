---
"@biomejs/biome": patch
---

Added the new nursery rule [`noArrayReverse`](https://biomejs.dev/linter/rules/no-array-reverse/), which suggests `toReversed()` instead of `reverse()` so the original array stays unchanged.

```ts
const array: number[] = [1, 2, 3];
const reversed = array.reverse(); // Also reverses `array`. Use `array.toReversed()` instead.
```
