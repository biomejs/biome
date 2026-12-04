---
"@biomejs/biome": patch
---

Fixed the formatting of Svelte and Astro expressions that end with a `//` comment, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome printed the closing `}` after the comment, which turned the comment into text of the page.

```diff
-<p>{total // in euros
-}</p>
+<p>
+	{total // in euros
+	}
+</p>
```
