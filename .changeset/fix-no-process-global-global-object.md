---
"@biomejs/biome": patch
---

Fixed [#13525](https://github.com/biomejs/biome/issues/13525): [`noProcessGlobal`](https://biomejs.dev/linter/rules/no-process-global/) no longer offers a fix for accesses through the global object, such as `globalThis.process` or `window["process"]`. Adding an import doesn't change what these accesses refer to, so `biome lint --write` no longer loops on them.
