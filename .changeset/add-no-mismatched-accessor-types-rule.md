---
"@biomejs/biome": patch
---

Added the nursery rule [`noMismatchedAccessorTypes`](https://biomejs.dev/linter/rules/no-mismatched-accessor-types/), which reports a getter whose return type isn't accepted by the setter of the same property. The rule compares built-in types, literal types, and unions of them.

For example, the following code is now reported, because the setter doesn't accept `undefined`:

```ts
interface Box {
  get value(): string | undefined;
  set value(newValue: string);
}
```
