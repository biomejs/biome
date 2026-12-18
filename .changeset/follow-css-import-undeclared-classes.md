---
"@biomejs/biome": patch
---

Fixed [#12753](https://github.com/biomejs/biome/issues/12753): [`noUndeclaredClasses`](https://biomejs.dev/linter/rules/no-undeclared-classes/) now follows `@import` chains between stylesheets. A class defined in a stylesheet that is imported by another stylesheet is no longer reported as undeclared:

```css
/* styles.css */
@import "./other.css";
```

```jsx
import "./styles.css";

// `other-class` is defined in other.css and is no longer reported
<div className="other-class" />;
```
