---
"@biomejs/biome": patch
---

Fixed [#13547](https://github.com/biomejs/biome/issues/13547): Updated the `useUnifiedTypeSignatures` unsafe fix to wrap function types in parentheses when merging them into a union type, preventing invalid TypeScript syntax.
