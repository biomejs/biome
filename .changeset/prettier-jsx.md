---
"@biomejs/biome": patch
---

Fixed the formatting of JSX to match Prettier. Biome now keeps a blank line between attributes, picks the quotes of attribute strings after decoding `&apos;` and `&quot;`, hugs `await` and calls with a trailing `!` in `{}`, keeps the line breaks between the children of `<fbt>`, and places comments in tag names, spread attributes and after an attribute's `=` like Prettier.

```diff
- <div id="&apos;" />;
+ <div id="'" />;
```
