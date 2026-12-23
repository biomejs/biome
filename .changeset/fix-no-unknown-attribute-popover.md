---
"@biomejs/biome": patch
---

Fixed [#12718](https://github.com/biomejs/biome/issues/12718): [`noUnknownAttribute`](https://biomejs.dev/linter/rules/no-unknown-attribute/) now accepts camelCase Popover API attributes (`popoverTarget`, `popoverTargetAction`, and `onBeforeToggle`) by default, and requires lowercase spellings only when `package.json` restricts React to versions below 19.
