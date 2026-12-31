---
"@biomejs/biome": patch
---

Added the type-aware nursery rule [`useUint8ArrayBase64`](https://biomejs.dev/linter/rules/use-uint8-array-base64/). It recommends the built-in `Uint8Array` methods for Base64 conversions and their options for URL-safe encoding and padding.

```js
const bytes = Buffer.from("Zm9v", "base64");
const unpadded = bytes.toBase64().replace(/=+$/, "");
```
