---
"@biomejs/biome": patch
---

Fixed false positives of [`useHeadingContent`](https://biomejs.dev/linter/rules/use-heading-content/), [`useAnchorContent`](https://biomejs.dev/linter/rules/use-anchor-content/), and [`useControlLabel`](https://biomejs.dev/linter/rules/use-control-label/) in HTML-ish files when Full Support is enabled. The rules reported an element as empty when its content is a `<slot>`. The following code is now valid:

```vue
<template>
  <h1><slot /></h1>
</template>
```
