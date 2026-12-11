// A comment after `as` never moves before the keyword
1 as /*
comment
*/const;
1 as /*
comment
*/
Foo;
1 satisfies /*
comment
*/
Foo;
1 as
/*
comment
*/
const;

// `const` doesn't print comments: they trail the expression before `as`
1 as /* comment */ const;
1 as // comment
const;
let w = a /* c1 */ as /* c2 */ const;

// The comment stays outside the arrow body
const y = () => a as /*
c
*/
const;
foo(1 as /*
comment
*/ const, 2);

// A multi-line comment after `as const` stays before the `;`
if (a) x = 1 as /*
c */ const
else y()
const v = 1 as /*
c */ const
