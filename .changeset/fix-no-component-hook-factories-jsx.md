---
"@biomejs/biome": patch
---

Fixed [#13644](https://github.com/biomejs/biome/issues/13644): the [`noComponentHookFactories`](https://biomejs.dev/linter/rules/no-component-hook-factories/) rule no longer reports capitalised named function expressions that neither render JSX nor call a hook, such as Vitest constructor mocks.
