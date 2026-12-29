---
"@biomejs/biome": patch
---

Fixed [#13901](https://github.com/biomejs/biome/issues/13901): [`useReactCompiler`](https://biomejs.dev/linter/rules/use-react-compiler/) now analyzes files that contain a `declare` statement, such as `declare const version: string;`. It also analyzes files that contain a `namespace` declaration, a function overload signature, a default-exported interface, or an assignment to a target wrapped in a type assertion, such as `value! = 1` or `(value as number) = 1`. Previously, the rule silently skipped these files.
