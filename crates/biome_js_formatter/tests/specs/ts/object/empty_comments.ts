// A block comment in an empty type literal or tuple stays inline
type A = {/* comment */};
type B = [/* comment */];
type C = {
  /* comment */
};
type D = [
  /* comment */
];

// Line comments and several comments break it
type E = {// comment
};
type F = [// comment
];
type G = {/* a */ /* b */};
type H = [/* a */ // b
];

// Nested in a group that fits on one line
let a: Foo<{/* comment */}, [/* comment */]>;
let b: {/* a */} | [/* b */];
let c: {// a
} | {// b
};
function f(x: {/* comment */}, y: [/* comment */]) {}

// Interface and class bodies still break
interface I {/* comment */}
class K {/* comment */}
