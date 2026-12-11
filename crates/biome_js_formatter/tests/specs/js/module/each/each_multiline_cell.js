describe("x", () => {
  describe.each`
      a    | b    | expected
      ${11111111111} | ${a().b(x => x).c().d()} | ${2}
      ${1} | ${2} | ${3}`("$a", () => {});
  test.each`
  a | b
  ${{ a: 1, b: () => { return 1; } }} | ${[1, 2]}
  ${x} | ${a().b(x => x).c().d()}
  `("x", () => {});
});
describe.each`
a    | b    | expected
${11111111111} | ${a().b(x => x).c().d()} | ${2}`
describe("a", () => {
  describe("b", () => {
    describe("c", () => {
      describe.each`
        a    | b    | expected
        ${11111111111} | ${a().b(x => x).c().d()} | ${2}
        ${1} | ${2} | ${3}
      `("$a", () => {});
    });
  });
});
test.each`
  a | b
  ${`multi
line`} | ${a().b(x => x).c().d()}
  ${x} | ${`x
  y`}
`("x", () => {});
