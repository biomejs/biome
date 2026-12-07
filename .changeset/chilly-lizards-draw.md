---
"@biomejs/biome": patch
---

Improved the performance of [`noImportCycles`](https://biomejs.dev/linter/rules/no-import-cycles/) in projects that have import cycles. When the rule searches for a cycle, it now skips the modules that cannot lead back to the file being checked.
