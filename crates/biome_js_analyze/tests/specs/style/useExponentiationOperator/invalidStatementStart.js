/* should generate diagnostics */
// The base would start a block or a declaration
const area = (name) => Math.pow({ small: 2, large: 3 }[name], 2);
const sum = (name) => Math.pow({ small: 2, large: 3 }[name], 2) + 1;
const comments = (name) => /* a */ Math.pow(/* b */ { small: 2 }[name], 2) /* c */;

Math.pow({ a: 1 }.a, 2);
Math.pow(function () {}.length, 2);
Math.pow(async function () {}.length, 2);
Math.pow(class {}.length, 2);
Math.pow({ a: 1 }.a, 2), foo;

foo
Math.pow({ a: 1 }.a, 2)

export default Math.pow(class {}.length, 2);

// The base is already in a position where an expression is expected
const value = Math.pow({ a: 1 }.a, 2);
const list = () => [Math.pow({ a: 1 }.a, 2)];
const right = () => 1 + Math.pow({ a: 1 }.a, 2);
const wrapped = () => (Math.pow({ a: 1 }.a, 2));
const block = () => { return Math.pow({ a: 1 }.a, 2); };
foo(Math.pow(function () {}.length, 2));
