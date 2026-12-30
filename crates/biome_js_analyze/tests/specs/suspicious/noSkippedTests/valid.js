/* should not generate diagnostics */
describe('foo', () => {});
it('foo', () => {});
test('foo', () => {});

describe.only('bar', () => {});
it.only('bar', () => {});
test.only('bar', () => {});

// Playwright: normal patterns
test.describe("suite", () => {
    test("test", async () => {});
});

test.describe.only("focused suite", () => {
    test("test", async () => {});
});

test.describe.parallel("parallel suite", () => {
    test("test", async () => {});
});

test.describe.serial("serial suite", () => {
    test("test", async () => {});
});

test("test with step", async () => {
    await test.step("step", async () => {});
});

// Table tests
describe.each([1, 2])("suite %i", (n) => {});
it.each([1, 2])("test %i", (n) => {});
test.each([1, 2])("test %i", (n) => {});
test.only.each([1, 2])("test %i", (n) => {});
test.for([1, 2])("test %i", (n) => {});
test.each`
  value
  ${1}
  ${2}
`("test $value", ({ value }) => {});

// Calls and tagged templates that aren't table tests
skipped.each([1, 2])("test %i", (n) => {});
items.skip.each([1, 2])("test %i", (n) => {});
test.skip.table([1, 2])("test %i", (n) => {});
