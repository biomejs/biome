# @biomejs/js-api

## 6.1.1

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
- Updated dependencies [[`e5076ae`](https://github.com/biomejs/biome/commit/e5076ae3f9275792a6420761d5579d499059eeb6)]:
  - @biomejs/wasm-bundler@2.6.13
  - @biomejs/wasm-nodejs@2.6.13
  - @biomejs/wasm-web@2.6.13

## 6.1.0

### Minor Changes

- [#9940](https://github.com/biomejs/biome/pull/9940) [`1aefcb1`](https://github.com/biomejs/biome/commit/1aefcb186f47df33685aeb2fdd249cd90bdf1892) Thanks [@regseb](https://github.com/regseb)! - Added `spanInBytesToSpanInCodeUnits` helper function in subpath exports of `@biomejs/js-api`.
  
  ```js
  import { spanInBytesToSpanInCodeUnits } from "@biomejs/js-api/nodejs";
  // Or:
  // import { spanInBytesToSpanInCodeUnits } from "@biomejs/js-api/bundler";
  // import { spanInBytesToSpanInCodeUnits } from "@biomejs/js-api/web";
  
  const [start, end] = spanInBytesToSpanInCodeUnits(
      diagnostic.location.span,
      content
  );
  const text = content.slice(start, end); // Correctly extracts the text
  ```

- [#8912](https://github.com/biomejs/biome/pull/8912) [`e9785d8`](https://github.com/biomejs/biome/commit/e9785d8ce949cd7ba3f9d64f4cb4a7f7f9034e60) Thanks [@dyc3](https://github.com/dyc3)! - Added GritQL search to `@biomejs/js-api`. Parse a pattern with `parsePattern()`, search content with `searchContent()`, and release the pattern with `dropPattern()`. Matches are returned as UTF-8 byte offsets; use `spanInBytesToSpanInCodeUnits()` to convert them before slicing the content.
  
  ```js
  const patternId = biome.parsePattern("`console.log($message)`", {
    defaultLanguage: "js",
  });
  const { matches } = biome.searchContent(projectKey, content, {
    filePath: "example.js",
    patternId,
  });
  biome.dropPattern(patternId);
  ```

### Patch Changes

- Updated dependencies []:
  - @biomejs/wasm-bundler@2.6.0
  - @biomejs/wasm-nodejs@2.6.0
  - @biomejs/wasm-web@2.6.0

## 6.0.0

### Minor Changes

- [#8944](https://github.com/biomejs/biome/pull/8944) [`8cd3da1`](https://github.com/biomejs/biome/commit/8cd3da1c9008109a17264ea60d1022a8373d3265) Thanks [@ash1day](https://github.com/ash1day)! - Added a new `spanInBytesToSpanInCodeUnits` helper function to convert byte-based spans from Biome diagnostics to UTF-16 code unit spans.

  Biome internally uses UTF-8 byte offsets for spans, but JavaScript strings use UTF-16 code units. This causes incorrect text extraction when using `string.slice()` with non-ASCII content. The new helper function correctly handles this conversion, including surrogate pairs and unpaired surrogates.

  ```js
  import { spanInBytesToSpanInCodeUnits } from "@biomejs/js-api";

  const [start, end] = spanInBytesToSpanInCodeUnits(
    diagnostic.location.span,
    content,
  );
  const text = content.slice(start, end); // Correctly extracts the text
  ```

### Patch Changes

- Updated dependencies []:
  - @biomejs/wasm-web@2.5.0
  - @biomejs/wasm-bundler@2.5.0
  - @biomejs/wasm-nodejs@2.5.0

## 5.0.0

### Patch Changes

- Updated dependencies []:
  - @biomejs/wasm-web@2.4.0
  - @biomejs/wasm-bundler@2.4.0
  - @biomejs/wasm-nodejs@2.4.0

## 4.0.0

### Patch Changes

- Updated dependencies []:
  - @biomejs/wasm-web@2.3.0
  - @biomejs/wasm-bundler@2.3.0
  - @biomejs/wasm-nodejs@2.3.0

## 3.0.0

### Patch Changes

- Updated dependencies [[`527db7f`](https://github.com/biomejs/biome/commit/527db7f7c142f8c95c6d4513603530220a4cc95c)]:
  - @biomejs/wasm-bundler@2.2.0
  - @biomejs/wasm-nodejs@2.2.0
  - @biomejs/wasm-web@2.2.0

## 2.0.3

### Patch Changes

- [#6785](https://github.com/biomejs/biome/pull/6785) [`085e3c7`](https://github.com/biomejs/biome/commit/085e3c756344c92adbf69d5270b93402ff9713e8) Thanks [@siketyan](https://github.com/siketyan)! - Fixed [#6722](https://github.com/biomejs/biome/issues/6772): Missing `dist/` files are now included in the `@biomejs/js-api` package. The previous release haven't fixed the issue properly.

## 2.0.2

### Patch Changes

- [#6780](https://github.com/biomejs/biome/pull/6780) [`563f3d5`](https://github.com/biomejs/biome/commit/563f3d5fbcfb220bf5c2a386be385a42d2a7069c) Thanks [@siketyan](https://github.com/siketyan)! - Fixed [#6722](https://github.com/biomejs/biome/issues/6772): Missing `dist/` files are now included in the `@biomejs/js-api` package. The previous release haven't fixed the issue properly.

- Updated dependencies []:
  - @biomejs/wasm-web@2.1.1
  - @biomejs/wasm-bundler@2.1.1
  - @biomejs/wasm-nodejs@2.1.1

## 2.0.1

### Patch Changes

- [#6776](https://github.com/biomejs/biome/pull/6776) [`08652d0`](https://github.com/biomejs/biome/commit/08652d0dfd34f84759597dc7f613cc260e362ee9) Thanks [@siketyan](https://github.com/siketyan)! - Fixed [#6722](https://github.com/biomejs/biome/issues/6772): Missing `dist/` files are now included in the `@biomejs/js-api` package.

## 2.0.0

### Minor Changes

- [#6535](https://github.com/biomejs/biome/pull/6535) [`d8c08e1`](https://github.com/biomejs/biome/commit/d8c08e1691a1b64cf48e86bd490bfe1485df3fa1) Thanks [@regseb](https://github.com/regseb)! - Biome's JavaScript Bindings now have specific [subpath exports](https://nodejs.org/api/packages.html#subpath-exports) for the three packages:
  - `import { Biome } from "@biomejs/js-api/bundler";`
  - `import { Biome } from "@biomejs/js-api/nodejs";`
  - `import { Biome } from "@biomejs/js-api/web";`

  These new subpath exports load only TypeScript declarations, whereas the default export loads declarations for all three packages. This was a problem if you checked your code with [`tsc`](https://www.typescriptlang.org/docs/handbook/compiler-options.html).
  - Old usage with default export (no subpath):

    ```js
    import { Biome, Distribution } from "@biomejs/js-api";

    const biome = await Biome.create({ distribution: Distribution.NODE });
    ```

  - New usage with a specific subpath export:

    ```js
    import { Biome } from "@biomejs/js-api/nodejs";

    const biome = new Biome();
    ```

### Patch Changes

- Updated dependencies []:
  - @biomejs/wasm-web@2.1.0
  - @biomejs/wasm-bundler@2.1.0
  - @biomejs/wasm-nodejs@2.1.0

## 1.0.0

### Minor Changes

- [`9d5d95f`](https://github.com/biomejs/biome/commit/9d5d95fffd5734522c8911db18c6d16ee6a96756) Thanks [@arendjr](https://github.com/arendjr)! - The package now requires `v2` of the WebAssembly packages. The internal APIs of Workspace are now `camelCase`.

### Patch Changes

- [`9d5d95f`](https://github.com/biomejs/biome/commit/9d5d95fffd5734522c8911db18c6d16ee6a96756) Thanks [@arendjr](https://github.com/arendjr)! - Removed wrong `openProject()` definition, and added JSDoc documentation.

- [`9d5d95f`](https://github.com/biomejs/biome/commit/9d5d95fffd5734522c8911db18c6d16ee6a96756) Thanks [@arendjr](https://github.com/arendjr)! - Fixed the type definition of `IFileFeaturesResult.featuresSupported`

- Updated dependencies [[`9d5d95f`](https://github.com/biomejs/biome/commit/9d5d95fffd5734522c8911db18c6d16ee6a96756)]:
  - @biomejs/wasm-web@2.0.0
  - @biomejs/wasm-nodejs@2.0.0
  - @biomejs/wasm-bundler@2.0.0
