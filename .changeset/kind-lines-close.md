---
"@biomejs/biome": patch
---

Fixed the formatting of Svelte and Astro expressions that end with a `//` comment when Full Support is enabled. Biome printed the closing `}` after the comment, which turned the comment into text of the page.

```diff
-<p>{total // in euros
-}</p>
+<p>
+	{total // in euros
+	}
+</p>
```
