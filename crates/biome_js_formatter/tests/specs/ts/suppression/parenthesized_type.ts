type A = (
  // biome-ignore format: test
  string   |   number
)[];

type B = (
  // biome-ignore format: test
  (  a  :  string  )  =>  void
) | undefined;

type C =
  | A
  // biome-ignore format: test
  | (  B   &   C  )
  | D;

type D =
  | A
  | (
      // biome-ignore format: test
      B   |   C
    )
  | E;

// biome-ignore format: test
type E = (  A   |   B  );

const x = (
  // biome-ignore format: test
  bar   as   Baz
).qux;

type F = (
  // biome-ignore format: test
  keyof   T
)[];
