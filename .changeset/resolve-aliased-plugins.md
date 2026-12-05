---
"@biomejs/biome": patch
---

Fixed `biome migrate eslint` ignoring the rules of plugins that a flat configuration registers under a custom name. For example, `ts/no-explicit-any` now migrates to [`noExplicitAny`](https://biomejs.dev/linter/rules/no-explicit-any/) when `ts` refers to `@typescript-eslint/eslint-plugin`.
