// A block comment in an empty array or object stays inline
a = [/* comment */];
a = {/* comment */};
a = [
  /* comment */
];
a = {
  /* comment */
};
const [/* comment */] = b;
const {/* comment */} = b;
[/* comment */] = b;
({/* comment */} = b);

// Line comments, several comments and multi-line comments break the container
a = [// comment
];
a = {// comment
};
a = [/* a */ /* b */];
a = {/* a */ // b
};
a = [// a
/* b */];
a = [
  /*
   * comment
   */
];
a = {/* a
b */};

// Nested in a group that fits on one line
foo([/* comment */], {/* comment */});
foo(() => [/* comment */]);
foo(() => ({/* comment */}));
function f(a = [/* comment */], b = {/* comment */}) {}
x = cond ? {/* comment */} : [/* comment */];
foo([// comment
], b);
someFunctionWithAVeryLongName(someArgumentWithAVeryLongName, {/* comment */});
someFunctionWithAVeryLongName(someArgumentWithAVeryLongName, [/* a longer comment */]);
const someVariableWithAVeryLongName = {/* a comment that does not fit on the line */};
