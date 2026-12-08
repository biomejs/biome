---
"@biomejs/biome": patch
---

Fixed an issue where an editor that reloaded its configuration could stop the Biome daemon from indexing new files that another editor still needed for the same project, for example for project rules such as [`noImportCycles`](https://biomejs.dev/linter/rules/no-import-cycles/). A project indexed for project rules now stays indexed for them until it is closed.
