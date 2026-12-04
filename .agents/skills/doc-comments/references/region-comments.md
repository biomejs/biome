# Region Comments

Long files group related items with paired region markers. Editors fold on the
markers. They exist for navigation, not documentation.

```rust
// #region FILE-LEVEL METHODS
...
// #endregion
```

- Pair every `// #region` with `// #endregion`.
- Name what the group contains. Use a plain label, or anchor the name to a
  function when the region holds one entry point and its private support code.
- Use regions only when folding helps in a long file, `impl`, or `trait` block.
- Give each item in a region its own rustdoc. A region name does not replace it.
- Use a region in place of an ad-hoc banner such as `// ----- helpers -----` or
  `// ==== TYPES ====`.
