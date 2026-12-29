// With `expand: always`, a block comment in an empty container breaks it
a = [/* comment */];
o = {/* comment */};
type T = {/* comment */};
type U = [/* comment */];
const [/* comment */] = b;
[/* comment */] = b;
foo([/* comment */], {/* comment */});
