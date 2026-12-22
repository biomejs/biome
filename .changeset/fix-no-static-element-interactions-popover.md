---
"@biomejs/biome": patch
---

Fixed [#12717](https://github.com/biomejs/biome/issues/12717): [`noStaticElementInteractions`](https://biomejs.dev/linter/rules/no-static-element-interactions/) no longer reports elements with a `popover` attribute. A click handler that closes the popover is now valid.

```jsx
<div popover="auto" onClick={(event) => event.currentTarget.hidePopover()}>
  Popover content
</div>
```
