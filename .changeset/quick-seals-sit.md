---
"@biomejs/biome": minor
---

Added [#6037](https://github.com/biomejs/biome/issues/6037). Use `javascript.resolver.tsconfigPath` to select a custom TypeScript configuration for JavaScript and TypeScript import resolution. Biome reads the selected configuration's path aliases and type roots in both the CLI and editor. In the editor, automatic refresh follows the project's watched folders.

Declare the required path mappings, `baseUrl`, and `typeRoots` in the selected file. Support for TypeScript configuration inheritance via `extends` is tracked in [#6055](https://github.com/biomejs/biome/issues/6055).

```json
{
  "javascript": {
    "resolver": {
      "tsconfigPath": "./configs/tsconfig.app.json"
    }
  }
}
```
