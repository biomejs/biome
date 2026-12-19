---
"@biomejs/biome": patch
---

Fixed a bug where the editor didn't react to changes in the files listed in [`extends`](https://biomejs.dev/reference/configuration/#extends). Biome now reloads the configuration when one of these files changes, except for the files inside `node_modules`.
