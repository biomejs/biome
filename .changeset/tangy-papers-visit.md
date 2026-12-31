---
"@biomejs/biome": patch
---

Fixed [#13959](https://github.com/biomejs/biome/issues/13959): [`useAdjacentOverloadSignatures`](https://biomejs.dev/linter/rules/use-adjacent-overload-signatures/) now reports overloads that are declared with `declare function` or `export declare function`, and overloads inside `export declare namespace`, `declare module`, and `declare global` blocks. Functions that aren't exported are now checked too, and a function with a body between two signatures now separates them.

For example, the last `greet` signature below is now reported:

```ts
export declare function greet(name: string): void;
export declare function leave(name: string): void;
export declare function greet(id: number): void;
```
