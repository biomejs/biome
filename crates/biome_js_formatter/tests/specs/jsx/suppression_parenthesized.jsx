class A extends (/* c */ /* biome-ignore format: test */ <div   />) {}

function returns() {
  return (
    // biome-ignore format: test
    <div   />
  );
}

const arrow = () => (
  // biome-ignore format: test
  <div   />
);

function returnsComment() {
  return (
    // other
    // biome-ignore format: test
    <div   />
  );
}
