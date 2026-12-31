---
"@biomejs/biome": patch
---

Fixed [#13902](https://github.com/biomejs/biome/issues/13902): [`useStringStartsEndsWith`](https://biomejs.dev/linter/rules/use-string-starts-ends-with/) now treats an index as the start of the string only when it is the literal `0`. It no longer reports `text.charAt(index) === "b"` when `index` is a variable that starts at `0` and changes later, such as a loop counter, where the unsafe fix to `text.startsWith("b")` changed the result.
