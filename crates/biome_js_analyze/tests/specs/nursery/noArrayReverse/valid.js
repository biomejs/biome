/* should not generate diagnostics */

const array = [1, 2, 3];
const items = [1, 2, 3];
let reversed;

reversed = [...array].toReversed();
reversed = array.toReversed();
reversed = [...array].reverse;
reversed = [...array].reverse?.();
reversed = array.reverse?.();
array.reverse();
array.reverse?.();
array?.reverse();
(array.reverse());
if (true) array.reverse();
first(), array.reverse();
reversed = array.reverse(extraArgument);
reversed = array["reverse"]();
reversed = array.#reverse();

// A lone array hole is not a spread copy
[,].reverse();
[, ,].reverse();
[...a, ...b].reverse();

// Values that are known not to be arrays
reversed = new Set(items).reverse();
const map = new Map();
reversed = map.reverse();
reversed = "text".reverse();
reversed = ({}).reverse();

// The return value is thrown away
void array.reverse();
array.reverse(), other();
for (array.reverse(); i < n; i++) {}
for (let i = 0; i < n; i++, array.reverse()) {}

// Values whose type is unknown
reversed = unresolved.reverse();
