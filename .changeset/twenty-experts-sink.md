---
"@biomejs/js-api": patch
"@biomejs/wasm-bundler": patch
"@biomejs/wasm-nodejs": patch
"@biomejs/wasm-web": patch
---

**Breaking change**: removed `Workspace.updateSettings()` from the `@biomejs/wasm-*` packages. These packages and `@biomejs/js-api` must be upgraded together, because `applyConfiguration()` fails when only one of them is upgraded.

If you use `@biomejs/js-api`, you don't need to change how you call `applyConfiguration()`, but its behavior changed:

- Each call now replaces the previous configuration instead of merging into it, so pass all the options that you need in the same call.
- When Biome rejects a configuration, for example because the Tailwind CSS stylesheet doesn't exist, the method now throws an error and keeps the previous configuration.

If you call a `@biomejs/wasm-*` package directly, use `scanProject()` instead:

```diff
- workspace.updateSettings({ projectKey, configuration });
+ workspace.scanProject({
+   projectKey,
+   configuration: { inline: configuration },
+   scanKind: "noScanner",
+   watch: false,
+   force: false,
+ });
```

Problems in the configuration are returned in `diagnostics`, and `configurationApplied` tells whether Biome uses the new configuration.
