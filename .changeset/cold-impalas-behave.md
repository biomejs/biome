---
"@biomejs/biome": patch
---

Fixed an issue on Windows where Biome started several `biome.exe` server processes when the first one was slow to start. Biome now starts one and waits for it.
