---
"@biomejs/biome": patch
---

Fixed false positives of [`useButtonType`](https://biomejs.dev/linter/rules/use-button-type/), [`useIframeTitle`](https://biomejs.dev/linter/rules/use-iframe-title/), [`useValidAnchor`](https://biomejs.dev/linter/rules/use-valid-anchor/), [`useMediaCaption`](https://biomejs.dev/linter/rules/use-media-caption/), and [`useIframeSandbox`](https://biomejs.dev/linter/rules/use-iframe-sandbox/) in Vue, Svelte, and Astro files when Full Support is enabled. The rules reported a missing attribute on an element with a spread attribute, which can provide it. The rules now ignore such elements, as they do in JSX. `useMediaCaption` ignores a `video` with a spread attribute, which can provide `muted`, but still reports an `audio`, because a spread attribute can't provide its caption track:

```svelte
<button {...props}>Save</button>
```
