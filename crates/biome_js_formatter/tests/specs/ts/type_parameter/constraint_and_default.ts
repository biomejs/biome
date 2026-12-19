// Defaults break after `=`
export type OuterType<
  LongerLongerLongerLongerInnerType = LongerLongerLongerLongerOtherType<OneMoreType>,
> = { a: 1 };
class Foo<LongerLongerLongerLongerLongerInnerType = LongerLongerLongerLongerLongerOtherType> {}
const f = <LongerLongerLongerLongerLongerInnerType = LongerLongerLongerLongerLongerOtherType,>() => {};

// Comments after `extends` and `=`
function a<
  T extends // comment
  A | B | C,
>() {}
function b<
  T = // comment
  A | B | C,
>() {}
function c<
  T = // comment
  A,
>() {}
type D<
  R extends Buffer | Stream | void = // first
  // second
  C,
> = R;
type E<
  R extends Buffer | Stream | void /* first */ = /* second */ C,
> = R;
interface F<
  T extends
  // own line
  A,
> {}

// Conditional types as constraints
type G<T extends (B extends C ? D : E)> = T;
type H<T extends B extends C ? D : E> = T;
type I = J extends infer U extends (string extends U ? 1 : 2) ? U : never;

// Several comments
interface K<
  T extends // first
  // second
  A = // third
  /* fourth */ B,
> {}
const l = <T extends // comment
  A,>() => {};

// After the `|` or `&` of a single-member type
type X<T extends | // c
  A> = T;
type Y<T = & // c
  A> = T;
