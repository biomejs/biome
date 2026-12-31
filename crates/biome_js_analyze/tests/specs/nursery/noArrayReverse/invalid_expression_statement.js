/* should generate diagnostics */

const array = [1, 2, 3];
const items = [1, 2, 3];
let reversed;

array.reverse();
array?.reverse();
(array.reverse());
[...array].reverse();
if (true) array.reverse();
void array.reverse();
array.reverse(), other();
for (array.reverse(); i < n; i++) {}
for (let i = 0; i < n; i++, array.reverse()) {}
