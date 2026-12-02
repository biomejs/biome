---
"@biomejs/biome": patch
---

Fixed the parser reporting false duplicate declarations in `let` and `const` destructuring patterns whose default values or computed keys declare their own bindings, such as `const [a = (b), b] = c` or `const [a = (b) => b, b] = c`. Bindings declared inside those expressions also no longer hide real duplicates, as in `const [a = () => { let b; }, a] = c`.
