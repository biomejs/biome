---
"@biomejs/biome": minor
---

Changed the default of `markdown.parser.frontmatter` to `true`. Biome now parses YAML frontmatter at the start of Markdown files, and formats it when `markdown.formatter.formatEmbeds` is enabled. Set the option to `false` to treat the leading `---` block as regular Markdown.

```diff
  ---
- title:    Title
- tags: [   a, b ]
+ title: Title
+ tags: [a, b]
  ---
```
