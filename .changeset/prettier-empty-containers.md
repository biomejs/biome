---
"@biomejs/biome": patch
---

Fixed the formatting of empty containers with comments to match Prettier. An empty array, object, tuple or type literal that only holds a block comment stays on one line unless `expand` is `always`, empty lines between the comments of an empty block, class, call or container are kept, and an empty line before an array hole is kept when the array breaks. A comment between an array hole's comma and the next element no longer moves before that comma.

```diff
- const a = [
-   /* comment */
- ];
+ const a = [/* comment */];
```
