---
"@biomejs/biome": patch
---

Fixed false positives of [`useHeadingContent`](https://biomejs.dev/linter/rules/use-heading-content/), [`useAnchorContent`](https://biomejs.dev/linter/rules/use-anchor-content/), and [`useControlLabel`](https://biomejs.dev/linter/rules/use-control-label/) in HTML, Vue, Svelte, and Astro files, as part of [#13384](https://github.com/biomejs/biome/issues/13384). The rules reported an element as empty when its content is a `<slot>`. The following code is now valid:

```vue
<template>
  <h1><slot /></h1>
</template>
```
