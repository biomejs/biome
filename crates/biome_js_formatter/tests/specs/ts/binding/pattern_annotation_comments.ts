// A comment between a destructuring pattern and its annotation stays before `:`
const []
  // bar
  : Foo = expr;
const [] // bar
: Foo = expr;
const {a, b} /* c */ : Foo = expr;
const [x] // c1
  // c2
  : Foo = expr;
function f([a]
  // c
  : Foo) {}
function g({a} /* c */ : Foo) {}
