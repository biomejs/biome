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
