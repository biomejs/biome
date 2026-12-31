---
"@biomejs/biome": patch
---

Added the nursery rule [`useUint8ArrayHex`](https://biomejs.dev/linter/rules/use-uint8-array-hex/). It suggests `toHex()` and `Uint8Array.fromHex()` for manual and Node.js `Buffer` hex conversions.

```js
const bytes = Buffer.from(text, "hex");
```
