---
"@biomejs/biome": patch
---

Fixed [#13331](https://github.com/biomejs/biome/issues/13331): the safe fix of [`useImportType`](https://biomejs.dev/linter/rules/use-import-type/) with the `separatedType` style no longer turns a default import used as a value into `import type`. For example, `import spec, { type A, B } from "./mod"` now keeps `spec` as a value import.
