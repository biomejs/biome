x = (
  // biome-ignore format: test
  <div   a="1" />
);

const a = (
  // biome-ignore format: test
  <div   a="1" />
);

const object = {
  a: (
    // biome-ignore format: test
    <div   a="1" />
  ),
};

class C {
  p = (
    // biome-ignore format: test
    <div   a="1" />
  );
}

function f(a = (
  // biome-ignore format: test
  <div   a="1" />
)) {}

const { b = (
  // biome-ignore format: test
  <div   a="1" />
) } = c;
