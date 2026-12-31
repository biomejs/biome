---
"@biomejs/biome": patch
---

Fixed [#13960](https://github.com/biomejs/biome/issues/13960): [`noUselessQualifier`](https://biomejs.dev/linter/rules/no-useless-qualifier/) now reports qualifiers before members declared without `export` in a `declare namespace` or in a namespace of a declaration file. TypeScript exports every declaration of these namespaces.

```ts
declare namespace Shop {
	type Id = string;
	interface Order {
		id: Shop.Id; // `Shop.` is now reported
	}
}
```
