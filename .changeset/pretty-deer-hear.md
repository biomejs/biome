---
"@biomejs/biome": minor
---

Added an unsafe fix to [useErrorCause](https://biomejs.dev/linter/rules/use-error-cause/) to pass the caught error as the cause when rethrowing.
The rule also recognizes causes passed to custom errors and errors caught by an enclosing catch clause.
