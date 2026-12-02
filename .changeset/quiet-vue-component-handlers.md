---
"@biomejs/biome": patch
---

Fixed [#10662](https://github.com/biomejs/biome/issues/10662): [`noStaticElementInteractions`](https://biomejs.dev/linter/rules/no-static-element-interactions/) no longer reports event handlers on elements that Vue renders as components, such as the built-in `<component>` element and elements with an `is="vue:..."` attribute.
