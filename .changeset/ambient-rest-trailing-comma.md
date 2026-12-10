---
"@biomejs/biome": patch
---

Fixed the parser rejecting a trailing comma after a rest parameter in ambient declarations, such as `declare function f(...args: any[],);`.
