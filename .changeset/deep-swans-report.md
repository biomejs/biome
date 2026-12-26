---
"@biomejs/biome": patch
---

Improved the performance of `noImportCycles` for modules with many imports. The rule resumes at the next import when it returns from a dependency.
