---
"@biomejs/biome": patch
---

Fixed [#13544](https://github.com/biomejs/biome/issues/13544): the code fix of [`useUnicodeRegex`](https://biomejs.dev/linter/rules/use-unicode-regex/) is now unsafe. Adding the `u` flag can change what a valid pattern matches. For example, `/k/i` starts matching the Kelvin sign, and `/^.$/` starts matching an emoji as a single character.
