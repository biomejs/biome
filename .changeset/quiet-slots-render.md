---
"@biomejs/biome": patch
---

Fixed [#10663](https://github.com/biomejs/biome/issues/10663): [`useAnchorContent`](https://biomejs.dev/linter/rules/use-anchor-content/) and [`useHeadingContent`](https://biomejs.dev/linter/rules/use-heading-content/) no longer report an anchor or heading whose only content is a `<slot>`, because the slot renders the content passed in by the parent component.
