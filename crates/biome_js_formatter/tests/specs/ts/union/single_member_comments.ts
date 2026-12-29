// A union or intersection with a single member prints only its member
export type aType = & // Comment
"VALUE";
export type bType = | // Comment
  "A";
export type cType = & /* Comment */
"VALUE";
export type dType = /* Comment */
& "VALUE";
export type fType = &
/* Comment */
"VALUE";
export type gType = | // first
  // second
  "C";
export type iType = /* Comment */ /* Comment */ & "VALUE";
export type lType = /* Comment */ &
// Comment
"VALUE";
type oType = // Comment
& // Comment
"VALUE";
type D6 /*0*/ = /*1*/ a & b;
type A1 =
  /* 1 */ | /* 2 */ (
    /* 3 */ | /* 4 */ {
        key: string;
      }
  );
type A6 = | (
  /*1*/ | (
    | (
          | A
          // A comment to force break
          | B
        )
  )
);
type B1 =
  | (
    & (
      (
          | A
          // A comment to force break
          | B
        )
    )
  );

// A comment after `=` of a type alias leads the type
type E = // comment
  B;

// Comments of a union inside a single-member union print once
type N1 =
  // c
  | (  B  |  C  );
type N2 = | (
  /* c */
  B  |  C  );
type N3 = Foo<| (
  // c
  B  |  C  )>;
let n4:
  // biome-ignore format: test
  | (  B  |  C  );
type N5 =
  // c1
  // c2
  | (  B  |  C  );
