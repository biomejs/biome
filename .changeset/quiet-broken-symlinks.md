---
"@biomejs/biome": patch
---

Fixed [#13662](https://github.com/biomejs/biome/issues/13662): Biome no longer reports `fs/dereferencedSymlink` for a broken symbolic link that is ignored, for example with a force-ignore pattern such as `"!!runtime"` in `files.includes`.
