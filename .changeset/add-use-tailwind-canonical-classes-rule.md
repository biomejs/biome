---
"@biomejs/biome": patch
---

Added the nursery rule [`useTailwindCanonicalClasses`](https://biomejs.dev/linter/rules/use-tailwind-canonical-classes/) for JavaScript and HTML. It reports Tailwind CSS classes that have a shorter form generating the same CSS, such as variant values in square brackets, opacity modifiers in square brackets, type hints that Tailwind CSS would infer anyway, arbitrary values that a theme key stands for, and arbitrary properties that a utility sets, and fixes them. Arbitrary values that equal a value of your theme, such as `rounded-[0.5rem]` for `rounded-lg`, are reported with an unsafe fix.

```jsx
<div className="data-[open]:flex bg-red-500/[50%] bg-[color:red]" />; // use `data-open:flex bg-red-500/50 bg-[red]`
<div className="rounded-(--radius-lg) [display:flex] w-[16px]" />; // use `rounded-lg flex w-4`
```
