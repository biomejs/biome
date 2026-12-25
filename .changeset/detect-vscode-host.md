---
"@biomejs/biome": patch
---

Fixed a false positive in [`noUndeclaredDependencies`](https://biomejs.dev/linter/rules/no-undeclared-dependencies/) for [VS Code extensions](https://github.com/biomejs/biome/issues/11012). When the nearest `package.json` declares `@types/vscode` or a VS Code engine range such as `"engines": { "vscode": "^1.80.0" }`, importing `vscode` no longer requires installing the module provided by the extension host.
