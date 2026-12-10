---
"@biomejs/biome": patch
---

Fixed [#13673](https://github.com/biomejs/biome/issues/13673): the Markdown parser no longer reports a false "Expected a list item" diagnostic when a list item indented by one space contains only a heading, thematic break, or fenced code block and the next item is not indented. The items now stay in one list.

```md
- a
 - # b
- c
```
