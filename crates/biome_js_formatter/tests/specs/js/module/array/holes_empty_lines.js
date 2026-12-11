// An empty line before a hole is kept when the array breaks
a = [
  1,

  ,
  2, // breaks
];
a = [
  1,

  // comment
  ,
  2,
];
a = [
  1,
  // comment

  ,
  2,
];
a = [
  1, // comment

  ,
  2,
];

// An empty line before a hole doesn't break the array
a = [
  1,

  ,
  2,
];
const [
  x,

  ,
  y,
] = q;
[
  x,

  ,
  y,
] = q;

// An empty line right after a hole is removed
a = [
  1,
  ,

  2, // breaks
];
a = [
  ,

  // comment
  2,
];
