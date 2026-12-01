---
"@biomejs/biome": patch
---

Fixed [#13538](https://github.com/biomejs/biome/issues/13538): Tailwind classes with an arbitrary value that calls a function whose name starts with `--`, such as `w-[--spacing(80)]` or `text-[--alpha(red/50%)]`, are parsed correctly again. [`useTailwindSortedClasses`](https://biomejs.dev/linter/rules/use-tailwind-sorted-classes/) no longer treats them as unknown classes or moves them to the front.
