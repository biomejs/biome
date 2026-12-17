---
"@biomejs/biome": patch
---

Fixed [#8431](https://github.com/biomejs/biome/issues/8431): [`noSuspiciousSemicolonInJsx`](https://biomejs.dev/linter/rules/no-suspicious-semicolon-in-jsx/) no longer reports semicolons inside `<script>` and `<style>` elements, where the content is code and not markup.
