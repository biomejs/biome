---
"@biomejs/biome": patch
---

Fixed [#13751](https://github.com/biomejs/biome/issues/13751) where the [`useTailwindSortedClasses`](https://biomejs.dev/linter/rules/use-tailwind-sorted-classes/) fix removed spaces between class names in strings joined with `+`. For example, it now sorts `"px-2 p-4 " + className` to `"p-4 px-2 " + className`.
