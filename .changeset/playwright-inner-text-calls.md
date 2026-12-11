---
"@biomejs/biome": patch
---

Fixed [#13645](https://github.com/biomejs/biome/issues/13645): [`useDomNodeTextContent`](https://biomejs.dev/linter/rules/use-dom-node-text-content/) no longer reports calls to an `innerText` method, such as Playwright's `locator.innerText()`.
