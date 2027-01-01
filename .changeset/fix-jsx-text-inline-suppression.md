---
"@biomejs/biome": patch
---

Fixed [#13904](https://github.com/biomejs/biome/issues/13904): `biome lint --suppress` no longer hangs when suppressing diagnostics inside multiline JSX text, such as [`noCommentText`](https://biomejs.dev/linter/rules/no-comment-text/). Biome now inserts the suppression comment before the offending line while preserving indentation and line endings.
