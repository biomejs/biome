---
"@biomejs/biome": patch
---

Fixed a stack overflow in [`noDocumentCookie`](https://biomejs.dev/linter/rules/no-document-cookie/) when variables are initialized from each other, such as `var a = b; var b = a; a.cookie = "x";`.
