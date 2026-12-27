---
"@biomejs/biome": patch
---

Fixed [#13876](https://github.com/biomejs/biome/issues/13876) where GritQL metavariables failed to match property names after `?.`. The pattern `a?.$b` now matches `a?.b`.
