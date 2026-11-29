---
"@biomejs/biome": patch
---

Added the new nursery rule [`usePackageJsonValidOs`](https://biomejs.dev/linter/rules/use-package-json-valid-os/), which reports an `os` field in `package.json` that isn't an array of known operating systems. The `os` field lists the operating systems that the package supports.

For example, the rule reports the following `package.json` file because `windows` isn't an operating system that package managers recognize. Package managers use `win32` instead:

```json
{
  "name": "my-package",
  "os": ["windows"]
}
```
