test("does something really long and complicated so I have to write a very long name for the test", <T>(done) => {
  console.log("hello!");
});

test("does something really long and complicated so I have to write a very long name for the test", function <T, U>(done) {
  console.log("hello!");
});

// A line comment keeps the type parameters broken
test("does something really long and complicated so I have to write a very long name for the test", <T, // comment
U>(done) => {
  console.log("hello!");
});
