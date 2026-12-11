---
"@biomejs/biome": patch
---

Fixed [#13544](https://github.com/biomejs/biome/issues/13544): the fix of [`useUnicodeRegex`](https://biomejs.dev/linter/rules/use-unicode-regex/) no longer adds the `u` flag when it can change what the regular expression matches. The rule still reports these regular expressions, for example `/k/i`, `/^.$/`, and `/a*/`.
