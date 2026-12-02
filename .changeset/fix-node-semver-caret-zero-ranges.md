---
"@biomejs/biome": patch
---

Fixed `node_semver` caret range expansion for `^0.0.0` and `^0.0` so that they match the expected upper bounds (`<0.0.1` and `<0.1.0`, respectively) when resolving `package.json` version ranges.
