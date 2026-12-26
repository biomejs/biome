---
"@biomejs/biome": patch
---

Fixed [#13706](https://github.com/biomejs/biome/issues/13706). [`noFloatingPromises`](https://biomejs.dev/linter/rules/no-floating-promises/) now reports unawaited promises returned by methods reached through TypeScript getter signatures on interfaces and object type literals, such as Prisma Client delegates.

```ts
interface Client {
	get user(): { findMany(): Promise<void> };
}
declare const prisma: Client;

prisma.user.findMany();
```
