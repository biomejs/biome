---
"@biomejs/biome": patch
---

Fixed [#13721](https://github.com/biomejs/biome/issues/13721): [`noUndeclaredCustomProperties`](https://biomejs.dev/linter/rules/no-undeclared-custom-properties/) no longer slows down on a file that is reached through many import chains, such as a component that many screens use. Checking such a file could take minutes when it used a custom property that neither the file nor the files it imports declare.
