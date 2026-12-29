---
"@biomejs/biome": patch
---

Fixed [#13901](https://github.com/biomejs/biome/issues/13901): [`useReactCompiler`](https://biomejs.dev/linter/rules/use-react-compiler/) now analyzes files that contain a `declare` statement, such as `declare const version: string;`. It also analyzes files that contain a `namespace` declaration or a function overload signature, unless that signature is a default export. Previously, the rule silently skipped these files.
