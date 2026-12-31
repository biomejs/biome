---
"@biomejs/biome": patch
---

Fixed negated globs with a leading `./` never matching. Biome now strips the `./` after a `!` or `!!` prefix as well, so `!./dist/**` in `files.includes` excludes `dist` as expected instead of silently matching nothing.
