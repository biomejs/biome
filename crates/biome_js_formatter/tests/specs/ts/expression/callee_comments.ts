// Comments before `(` without arguments stay before `(`
call // 1
();
call
// 2
();
call /* 3 */ ();
call
/* 4 */
?.();

// A line comment that ends the callee's line stays before `(`
call // 5
(1);
call /* 6 */ // 7
(1);
call // 8
// 9
(1);
call // 10
/* 11 */ (1);
new Foo // 12
(1);
call<T> // 13
(1);

// Other comments move into the arguments
call /* 14 */ (1);
call
/* 15 */ // 16
(1);

// Member chains
a.b.foo // 17
(1).bar();
foo<T> // 18
(1).bar().baz().qux();

// Inside other expressions
const x = foo // 19
(1);
bar(foo // 20
(1));

// An own-line comment before the type arguments stays on its own line
foo
// 21
<string>(1);
foo
/* 22 */
<string>();
