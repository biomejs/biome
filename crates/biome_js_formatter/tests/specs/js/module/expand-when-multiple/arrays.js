const single = [1];
const multiple = [1, 2, 3];
const empty = [];
const expandedSingle = [
  1,
];
const expandedMultiple = [
  1, 2,
];
const nested = [[1, 2], { a: 1, b: 2 }];
const singleNested = [{ a: 1 }];
const nestedObject = [{ a: 1, b: 2 }];
const nestedArray = [[1, 2]];
const holes = [, ,];
const spread = [...other, 1];
const nestedSpread = [...[1, 2]];
const comments = [/* first */ 1, /* between */ 2 /* last */];
const lineComment = [1 // last
];
const emptyComment = [/* empty */];
const emptyLineComment = [// empty
];
const leadingLineComment = [
  // first
  1
];
const longSingle = [firstArgument + secondArgument + thirdArgument + fourthArgument + fifthArgument];
consume([1, 2]);
const template = `${[1, 2]}`;
// biome-ignore format: Preserve the explicit layout
const suppressed = [1, 2];
