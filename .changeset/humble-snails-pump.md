---
"@biomejs/biome": patch
---

Fixed the safe fix of [`noExtraBooleanCast`](https://biomejs.dev/linter/rules/no-extra-boolean-cast/), which removed required parentheses. For example, `if (Boolean(a || b) && c)` is now fixed to `if ((a || b) && c)` instead of `if (a || b && c)`, and `if (!Boolean(a in b))` to `if (!(a in b))` instead of `if (!a in b)`. The fix also no longer produces a syntax error when the argument is followed by a line comment.
