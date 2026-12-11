// A suppression comment in parentheses suppresses the node in them and moves before the `(`.
(
  // biome-ignore format: test
  []
).forEach(  item  =>  item  );

(
  // biome-ignore format: test
  a   +   b
).c();

const value = (
  // biome-ignore format: test
  a   +   b
).c;

call(  (
  // biome-ignore format: test
  a   ||   b
), other  );

function returns() {
  return (
    // biome-ignore format: test
    a   ||   b
  ).c;
}

function* yields() {
  yield (
    // biome-ignore format: test
    a   +   b
  );
}

const sequence = () => (
  // biome-ignore format: test
  first   ,   last
);

const unary = +(
  // biome-ignore format: test
  first   ,   last
);

const decorated = (
  // biome-ignore format: test
  @decorator   class   {}
);

// Two comments after the `(`.
(
  // biome-ignore format: test
  // other
  a   +   b
).c();

(
  // other
  // biome-ignore format: test
  a   +   b
).c();

(
  /* other */ // biome-ignore format: test
  a   +   b
).c();

(
  // biome-ignore format: test
  /* other */ a   +   b
).c();

// A suppression comment outside of the parentheses keeps the parentheses that the node needs.
// biome-ignore format: test
(  a   ,   b  );

const needed = (
  // biome-ignore format: test
  a   ,   b
);

!(
  // biome-ignore format: test
  a   &&   b
);
