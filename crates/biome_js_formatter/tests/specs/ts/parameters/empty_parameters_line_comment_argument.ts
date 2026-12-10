foo((
// foo
): string => {});
foo(a, (
// foo
) => {
  body();
});
foo((/* c */) => {});
foo(function (
// foo
) {});
foo((
// foo
) => a);
foo(function (
// foo
): string {});
foo(async (
// foo
) => {});
setTimeout((
  // first argument
) => {
  x();
}, 500);
foo(<T,>(
// foo
) => {});
setTimeout(function (
  // first argument
) {
  x();
}, 500);
