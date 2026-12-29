---
"@biomejs/biome": patch
---

Fixed [#13901](https://github.com/biomejs/biome/issues/13901): [`useReactCompiler`](https://biomejs.dev/linter/rules/use-react-compiler/) now analyzes files that contain non-exported TypeScript ambient (`declare`) statements, including `declare const`, `declare function`, `declare module`, and `declare global`. Previously, the rule silently skipped these files.
