---
"@biomejs/biome": patch
---

Fixed range formatting in editors to match Prettier 3.10 more closely. A selection that contains only whitespace no longer reformats the statements around it: at the top level it changes nothing, and inside a block it formats that block. A selection that starts in the middle of a line within one statement no longer moves that statement to a new line, and a selection inside a function body formats only the body.
