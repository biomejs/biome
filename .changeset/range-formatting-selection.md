---
"@biomejs/biome": patch
---

Fixed range formatting in editors so that it matches Prettier 3.10. A selection that contains only whitespace no longer reformats the statements around it, and a selection that starts inside a statement no longer moves that statement to a new line. A selection inside a function body now formats only the body, indented like its line.
