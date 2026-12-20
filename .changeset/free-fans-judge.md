---
"@biomejs/biome": minor
---

Added `biome migrate eslint --include-suppressions` to migrate supported ESLint next-line suppression comments in JavaScript and TypeScript files. Pass `--write` to apply the changes. The command skips directories with nested ESLint configurations.
