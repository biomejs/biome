---
"@biomejs/biome": patch
---

Fixed [#10800](https://github.com/biomejs/biome/issues/10800): [`noUnknownFunction`](https://biomejs.dev/linter/rules/no-unknown-function/) recognizes an SCSS function declared in a stylesheet that the current file loads with `@use` or `@forward`. `bpx()` is accepted when `@use "fns" as *` loads a module that declares `@function bpx`. Legacy `@import` is unchanged.
