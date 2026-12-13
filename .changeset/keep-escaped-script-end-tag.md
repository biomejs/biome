---
"@biomejs/biome": patch
---

Fixed [#13738](https://github.com/biomejs/biome/issues/13738): [`noUselessEscapeInString`](https://biomejs.dev/linter/rules/no-useless-escape-in-string/) no longer reports the escaped slash in `"<\/script>"`. Removing it would close an inline `<script>` element early.
