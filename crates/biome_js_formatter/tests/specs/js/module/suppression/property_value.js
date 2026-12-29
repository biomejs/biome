const object = {
  matrix: // biome-ignore format: test
    new Float32Array([
      0, 0,
      1, 0,
    ]),
  a: // biome-ignore format: test
    new   Foo(  1,2 ),
  "quoted": // biome-ignore format: test
    new   Foo(  1,2 ),
  [computed]: // biome-ignore format: test
    new   Foo(  1,2 ),
  first: // biome-ignore format: test
    // other
    new   Foo(  1,2 ),
  second: // other
    // biome-ignore format: test
    new   Foo(  1,2 ),
  third: // other
    new   Foo(  1,2 ),
};
