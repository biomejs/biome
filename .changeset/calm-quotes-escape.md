---
"@biomejs/biome": patch
---

Fixed [#13875](https://github.com/biomejs/biome/issues/13875) and [#13314](https://github.com/biomejs/biome/issues/13314): GritQL strings now unescape only the character that follows a backslash. Patterns such as `"\"return\""` match `"return"`, and plugin messages that contain `\"` are no longer garbled.
