# @biomejs/wasm-bundler

## 2.6.13

### Patch Changes

- [#13794](https://github.com/biomejs/biome/pull/13794) [`e5076ae`](https://github.com/biomejs/biome/commit/e5076ae3f9275792a6420761d5579d499059eeb6) Thanks [@ematipico](https://github.com/ematipico)! - **Breaking change**: removed `Workspace.updateSettings()` from the `@biomejs/wasm-*` packages. These packages and `@biomejs/js-api` must be upgraded together, because `applyConfiguration()` fails when only one of them is upgraded.
  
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

## 2.6.12

No changes in this release.

## 2.6.11

No changes in this release.

## 2.6.10

No changes in this release.

## 2.6.9

No changes in this release.

## 2.6.8

No changes in this release.

## 2.6.7

No changes in this release.

## 2.6.6

No changes in this release.

## 2.6.5

No changes in this release.

## 2.6.4

No changes in this release.

## 2.6.3

No changes in this release.

## 2.6.2

No changes in this release.

## 2.6.1

No changes in this release.

## 2.6.0

No changes in this release.

## 2.5.15

No changes in this release.

## 2.5.14

No changes in this release.

## 2.5.13

## 2.5.12

## 2.5.11

## 2.5.10

## 2.5.9

## 2.5.8

## 2.5.7

## 2.5.6

## 2.5.5

## 2.5.4

## 2.5.3

## 2.5.2

## 2.5.1

## 2.5.0

## 2.4.16

## 2.4.15

## 2.4.14

## 2.4.13

## 2.4.12

## 2.4.11

## 2.4.10

## 2.4.9

## 2.4.8

## 2.4.7

## 2.4.6

## 2.4.5

## 2.4.4

## 2.4.3

## 2.4.2

## 2.4.1

## 2.4.0

## 2.3.15

## 2.3.14

## 2.3.13

## 2.3.12

## 2.3.11

## 2.3.10

## 2.3.9

## 2.3.8

## 2.3.7

## 2.3.6

## 2.3.5

## 2.3.4

## 2.3.3

## 2.3.2

## 2.3.1

## 2.3.0

## 2.2.7

## 2.2.6

## 2.2.5

## 2.2.4

## 2.2.4

## 2.2.3

## 2.2.2

## 2.2.1

### Patch Changes

- [#7281](https://github.com/biomejs/biome/pull/7281) [`6436180`](https://github.com/biomejs/biome/commit/6436180f4a3b257e2de018bac45c99a76eff58be) Thanks [@ematipico](https://github.com/ematipico)! - Fixed an issue where the function `scanProject` wouldn't work as expected.

## 2.2.0

### Minor Changes

- [#6896](https://github.com/biomejs/biome/pull/6896) [`527db7f`](https://github.com/biomejs/biome/commit/527db7f7c142f8c95c6d4513603530220a4cc95c) Thanks [@ematipico](https://github.com/ematipico)! - Added new functions to the `@biomejs/wasm-*` packages:
  - `fileExists`: returns whether the input file exists in the workspace.
  - `isPathIgnored`: returns whether the input path is ignored.
  - `updateModuleGraph`: updates the internal module graph of the input path.
  - `getModuleGraph`: it returns a serialized version of the internal module graph.
  - `scanProject`: scans the files and directories in the project to build the internal module graph.

## 2.1.4

## 2.1.3

## 2.1.2

## 2.1.1

## 2.1.0

## 2.0.6

## 2.0.5

## 2.0.4

## 2.0.3

## 2.0.2

## 2.0.1

## 2.0.0

### Patch Changes

- [`9d5d95f`](https://github.com/biomejs/biome/commit/9d5d95fffd5734522c8911db18c6d16ee6a96756) Thanks [@arendjr](https://github.com/arendjr)! - Fixed the type definition of `IFileFeaturesResult.featuresSupported`
