---
"@biomejs/biome": patch
---

Fixed the inline configuration of the editor extensions replacing whole sections of the project configuration. The options that `inlineConfig` sets now override the ones of `biome.json`, and the other options keep their values. For example, setting only [`noConsole`](https://biomejs.dev/linter/rules/no-console/) to `"off"` in `inlineConfig` no longer turns back on the rules that `biome.json` turns off.
