---
"@biomejs/biome": patch
---

Fixed the formatting of TypeScript types to match Prettier, including unions, intersections, mapped types, type parameter defaults, type arguments, and the comments around them. The formatter no longer removes the parentheses around a conditional type in an `infer` constraint, which changed the meaning of the type:

```diff
- type A<T> = T extends infer U extends string extends U ? 1 : 2 ? U : never;
+ type A<T> = T extends infer U extends (string extends U ? 1 : 2) ? U : never;
```
