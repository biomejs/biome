---
"@biomejs/biome": minor
---

Added an unsafe fix to [useErrorCause](https://biomejs.dev/linter/rules/use-error-cause/) to pass the caught error as the cause when rethrowing. When the catch clause has no parameter, the fix adds a collision-free binding such as `err`.
The rule also recognizes causes passed to custom errors and errors caught by an enclosing catch clause.
