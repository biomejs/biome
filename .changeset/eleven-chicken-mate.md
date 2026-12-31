---
"@biomejs/biome": patch
---

Added the nursery rule [`noUnknownMediaFeatureValue`](https://biomejs.dev/linter/rules/no-unknown-media-feature-value/), which disallows values that a CSS media feature does not accept.

```css
@media (hover: pointer) {}
@media (min-width: 768) {}
```
