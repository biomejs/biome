interface A {
  a: // a
    B;
  b?: // b
    B;
  c:
    // c
    B;
  d: // d1
    // d2
    B;
  e: /* e1 */ // e2
    B;
  f: // f1
    /* f2 */ B;
  g: // g
    B | C;
  h: // h
    B<C>;
}
type T = { a: // a
  B; b: number };
const v: { a: // a
  B } = {};
f<{ a: // a
  B }>();
// After the `|` or `&` of a single-member type
interface W {
  x: | // c
    "A";
  y: & // c
    "A";
}
// Comments that can't move to the end of the line stay in place
type X = {
  p: // a
  // b
  B;
};
interface Y {
  other: // c1
    // c2
    C; // c3
  one: // c1
    C; // c3
  object: // c1
    { x: string; // c2
    y: number };
  own:
    // c
    B;
}
