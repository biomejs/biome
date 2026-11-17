---
"@biomejs/biome": patch
---

Fixed a false parse error on Tailwind CSS class strings joined with `+`. Biome no longer reports `bg-` in `"bg-" + color` as an incomplete class, because the class continues after the string. Class strings in template literals, such as `` `bg-${color}` ``, already behaved this way.
