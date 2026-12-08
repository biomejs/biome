---
"@biomejs/biome": patch
---

Fixed [#13667](https://github.com/biomejs/biome/issues/13667), where format on type and format range wasn't properly wired for Markdown and YAML languages. Now the Biome Language Server doesn't throw an error anymore, and it correctly formats the files.
