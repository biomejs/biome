---
"@biomejs/biome": patch
---

Fixed `--write` and the editor's fix-all action for the embedded code of JavaScript files with `javascript.experimentalEmbeddedSnippetsEnabled` and of Markdown files with `markdown.analyzeEmbeds`, such as a CSS template literal or a fenced code block. A `biome-ignore` comment of the file hid the diagnostics of the embedded code that it covers, but Biome still applied their fixes. Biome now leaves the ignored code unchanged:

```js
// biome-ignore lint/nursery/useConsistentFontWeightNotation: keep the keyword
const Title = styled.h1`font-weight: bold;`;
```
