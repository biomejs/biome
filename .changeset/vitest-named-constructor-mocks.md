---
"@biomejs/biome": patch
---

Fixed [#13644](https://github.com/biomejs/biome/issues/13644): [`noComponentHookFactories`](https://biomejs.dev/linter/rules/no-component-hook-factories/) no longer mistakes a named Vitest `vi.fn()` mock implementation for a nested React component.
