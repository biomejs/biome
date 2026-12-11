// An empty line before a hole is kept in front of its comma
a = [
  1,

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
  1,
  // comment

  ,
  2,
];

// An empty line right after a hole is removed
a = [
  1,
  ,

  2,
];
a = [
  ,

  // comment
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
