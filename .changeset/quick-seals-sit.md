---
"@biomejs/biome": minor
---

Added [#6037](https://github.com/biomejs/biome/issues/6037). Use `javascript.resolver.tsconfigPath` to select a custom TypeScript configuration for JavaScript and TypeScript import resolution. Biome reads the selected configuration's path aliases and type roots in both the CLI and editor. In the editor, automatic refresh follows the project's watched folders.

```json
{
  "javascript": {
    "resolver": {
      "tsconfigPath": "./configs/tsconfig.app.json"
    }
  }
}
```
