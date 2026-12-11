// A comment after a hole's comma leads the next element
a = [1, , /* c */ 2];
[a, , /* c */ b] = q;
const [x, , /* c */ y] = q;
a = [
  1,
  , // after the hole
  2,
];

// A comment before a hole's comma stays before it
a = [1, /* c */ , 2];
a = [1, /* c */ ,];

// An end-of-line comment before a hole's comma stays on the line before
a = [
  1, // trailing
  ,
  2,
];
const [
  x, // trailing
  ,
  y,
] = q;

// An end-of-line comment between two holes stays between their commas
a = [1, , /* c */
  , 2];
const [x, , /* c */
  , y] = q;
[x, , /* c */
  , y] = q;
a = [1, , // c
  , 2];

// An own-line comment before holes moves after them
a = [
  1,
  /* c */ ,

  2,
];
a = [1,
  // c
  , , 2];
a = [ // c
  , , 2];
