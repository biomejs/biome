---
"@biomejs/biome": patch
---

Added the opt-in nursery rule [`noEslintSuppressions`](https://biomejs.dev/linter/rules/no-eslint-suppressions/) to report ESLint suppression comments and migrate unambiguous next-line directives to Biome suppressions.

```diff
-// eslint-disable-next-line no-debugger -- temporary breakpoint
+// biome-ignore lint/suspicious/noDebugger: temporary breakpoint
 debugger;
```
