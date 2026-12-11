---
"@biomejs/biome": patch
---

Fixed [`useShorthandFunctionType`](https://biomejs.dev/linter/rules/use-shorthand-function-type/) reporting a call signature when its interface or object type contains comments between the braces. The safe fix rebuilt the whole type and could remove those comments, so the rule now ignores such call signatures.
