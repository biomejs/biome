---
"@biomejs/biome": patch
---

Fixed [#13321](https://github.com/biomejs/biome/issues/13321): `useExhaustiveDependencies` no longer reports component or hook parameter dependencies with the `"Outer scope values aren't valid dependencies..."` diagnostic note when they are unnecessary.
