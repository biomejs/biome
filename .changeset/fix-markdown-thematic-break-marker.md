---
"@biomejs/biome": patch
---

Changed the Markdown formatter to choose thematic break markers as Prettier does. A thematic break that starts the document prints as `***`, and a thematic break inside a list alternates between `***` and `---` with the list's markers instead of changing the list's bullet to `+`.

```diff
- + ---
+ - ***
```
