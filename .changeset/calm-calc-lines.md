---
"@biomejs/biome": patch
---

Fixed the CSS formatter to indent the continuation lines of a math expression that doesn't fit on one line, matching Prettier:

```css
a {
  padding-bottom: calc(
    var(--footer-with-support-link-height) +
      var(--header-height-new)
  );
}
```
