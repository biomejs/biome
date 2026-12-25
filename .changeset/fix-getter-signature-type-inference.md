---
"@biomejs/biome": patch
---

Fixed [#13706](https://github.com/biomejs/biome/issues/13706): Biome now infers the return type of TypeScript getter signatures on interfaces, object types, and ambient or abstract classes instead of dropping them or wrapping them as optional. As a result, [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/) now reports unawaited promises reached through getter properties such as Prisma Client model delegates.
