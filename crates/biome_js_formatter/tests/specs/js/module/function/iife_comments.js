x = (// leading
  function () {})();
x = (/* block */ function () {})();
x = (function () {} /* trailing */)();
x = (function () {}
  // trailing line
)();
x = (/* tag */ () => {})``;
x = (/** @param {number} a */ (a) => a)(1);
x = (/* not a callee */ function () {}).call();
x = new (/* new callee */ function () {})();
x = foo(/* in args */ (function () {})());
x = /* outside */ (function () {})();
foo((/* c */ function () {})(), b);
const y = (/* long comment that does not fit on the line with the function */ function () { return 1; })();

a = (foo /* callee */)();
a = new (A /* callee */)();
a = foo /* callee */ ();
