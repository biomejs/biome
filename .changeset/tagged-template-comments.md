---
"@biomejs/biome": patch
---

Fixed a bug in the JavaScript formatter that moved comments between a template tag and its template into the template string. The formatter also keeps a line comment after an object before the `.` that follows it, and breaks nested arrays inside `${}`, like Prettier.

```diff
- foo`// comment
- x`;
+ foo
+ // comment
+ `x`;
```
