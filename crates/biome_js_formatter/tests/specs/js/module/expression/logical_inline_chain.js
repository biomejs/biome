value = abilities ?? ["foo", "bar", "bar"] ?? ["foo", "bar", "bar", "veryVeryVeryVeryVeryVeryVeryLongKey"];
const object = abilities ?? { a: 1, b: 2 } ?? { a: 1, b: 2, c: 3, veryVeryVeryVeryVeryVeryVeryLongKey: true };
const mixed = abilities ?? fallback ?? { a: 1, b: 2, c: 3, veryVeryVeryVeryVeryVeryVeryVeryLongKey: true };
call(abilities ?? ["foo", "bar"] ?? ["foo", "bar", "bar", "veryVeryVeryVeryVeryVeryVeryVeryLongKey"]);

x = a &&
  // c1
  // c2
  { b: 1 };
x = a && // c0
  // c1
  { b: 1 };
foo(a &&
  // c1
  /* c2 */
  { b: 1 });
const f = () => a &&
  // c1
  [1, 2];
