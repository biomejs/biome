/* should generate diagnostics */
describe.skip.each([1, 2])("suite %i", (n) => {});
it.skip.each([1, 2])("test %i", (n) => {});
test.skip.each([1, 2])("test %i", (n) => {});
suite.skip.each([1, 2])("suite %i", (n) => {});
test.concurrent.skip.each([1, 2])("test %i", (n) => {});
test.skip.for([1, 2])("test %i", (n) => {});
test.skip.prop([fc.integer()])("test property", (n) => {});

// Tagged template tables
test.skip.each`
  value
  ${1}
  ${2}
`("test $value", ({ value }) => {});

// Prefixed names
xdescribe.each([1, 2])("suite %i", (n) => {});
xit.each([1, 2])("test %i", (n) => {});
xtest.each([1, 2])("test %i", (n) => {});
xtest.each`
  value
  ${1}
  ${2}
`("test $value", ({ value }) => {});

// Bracket notation
test["skip"].each([1, 2])("test %i", (n) => {});
