---
"@biomejs/biome": patch
---

Fixed [#13672](https://github.com/biomejs/biome/issues/13672): the Markdown parser no longer reports "Parser made no progress" when a tab follows the space after a block quote marker and precedes an HTML block. An indented HTML block in a block quote inside a list item, such as `1. >  <div>`, also keeps its content instead of being split into an empty block and a second block.

```md
> 	<!-- -->
```
