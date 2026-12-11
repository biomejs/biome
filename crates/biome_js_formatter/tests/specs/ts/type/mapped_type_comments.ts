// Comments before `[`
type A = { /* a */ [K in T]: V };
type B = {
  /* b1 */ /* b2 */
  [K in T]: V;
};
type C = {
  // c1

  // c2
  readonly [K in T]: V;
};
type D = {
  /* a long long long long long long long long long long long long long long comment */ [K in T]: V;
};

// Comments after `]`
type E = { [K in T] /* e */: V };
type F = { [K in T as `get${K}`] /* f */: V };
type G = { [K in T]: // g
  V };
type H = {
  [K in T]:
  // h
  V;
};
type I = { [K in T]: /* i */
  V };

// Comments around the key type
type J = {
  [K in
  // j
  T]: V;
};
type L = {
  [K in // l
  T]: V;
};
type M = { [/* m */ K in T]: V };

// Inside groups
call<{ [K in T] /* n */: V }>();
const o: Record<string, { [K in T]: // o
  V }> = {};

// Long keys
type P = {
  [Key in keyof SomeLongObjectTypeName as Key extends string ? `prefix${Key}` : never]: V;
};
type Q = {
  [Key in | AAAAAAAAAAAAAAAAAAAAA | BBBBBBBBBBBBBBBBBBBBBBBBB | CCCCCCCCCCCCCCCCCCCCCCCCCCC]: V;
};

// Expanded only for a line break directly after `{`
type R = { readonly
  [K in T]: V };
type S = { [
  K in T]: V };
type U = {
  [K in T]: V };

// Comments on their own line between `]` and `:` stay outside of the brackets
type V = {
  [K in T]
  // v
  : V;
};
type W = { [K in T]: | // w
  "A" };
