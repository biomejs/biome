---
"@biomejs/biome": patch
---

Fixed [#13106](https://github.com/biomejs/biome/issues/13106): [`noNoninteractiveTabindex`](https://biomejs.dev/linter/rules/no-noninteractive-tabindex/) no longer reports elements that have an `aria-activedescendant` attribute, avoiding a conflict with [`useAriaActivedescendantWithTabindex`](https://biomejs.dev/linter/rules/use-aria-activedescendant-with-tabindex/).
