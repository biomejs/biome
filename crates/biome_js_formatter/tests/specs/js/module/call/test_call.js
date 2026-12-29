// Optional calls aren't test calls
describe?.("some string some string some string some string some string some string some string", (done) => {});
it.only?.("some string some string some string some string some string some string some string", () => {});

// Comments around the arguments disable the test-call layout
test("comments after callback", () => {
  run();
}, // first
// second
60000);

test("comments before callback", // first
// second
() => {
  run();
});

it("does something really long and complicated so I have to write a very long name", /* a */ () => {
  run();
});

// Comments inside the callback keep the test-call layout
it("does something really long and complicated so I have to write a very long name for the test", () => {
  // code
});

// The callback of a wrapper such as `inject` breaks its parameters when they don't fit
it("does something really long and complicated so I have to write a very long name for the test", inject(($fooServiceLongName, $barServiceLongName) => {
  // code
}));
beforeEach(inject(($fooService, $barService) => {
  // code
}));
it?.("does something really long", inject((aVeryLongParameterName, anotherVeryLongParameterName, thirdParamXYZ) => { foo(); }));
it("does something really long", /* c */ inject((aVeryLongParameterName, anotherVeryLongParameterName, third) => { foo(); }));
