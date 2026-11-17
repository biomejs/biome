---
"@biomejs/biome": patch
---

Added the nursery rule [`noTailwindUnknownClasses`](https://biomejs.dev/linter/rules/no-tailwind-unknown-classes/) for JavaScript and HTML. It reports classes that Tailwind CSS doesn't generate styles for, such as misspelled classes and variants. It knows the theme values, utilities, variants, and CSS classes defined in the stylesheet set by `tailwind.stylesheet`.

```jsx
<div className="flex-cols hovr:underline" />; // both classes are reported
```
