// A comment in removed parentheses that end a statement prints after the `;`
a = (b /* assignment */);
let x = (y /* variable */);
a = b ? c : (d /* conditional */);
a = b + (c /* binary */);
a = (b.c /* member */);
a = (b() /* call */);
async function f() {
	a = (await b /* await */);
	throw (error /* throw */);
}
let u = () => (c /* arrow body */);
const g = () => (() => c /* arrow chain */);
const h = (a) => (b) => (c /* curried */);
let o = () => ({} /* object body */);
export default (value /* export default */);
a = (b /* first */ /* second */) /* third */;
a = (b // line
/* own line */);
a = (b /* no semicolon */)
;[1].map(x)
class A {
	p = (q /* property */);
	r = (s /* property without semicolon */)
}

// Comments stay inside parentheses that the formatter keeps
x = (y, (z /* sequence */));
x = a + (b, c /* binary */);
x = a ? b : (c, d /* conditional */);
x = a || (b, c /* logical */);
x = a + (b = c /* assignment */);
x = a + (b, (c /* nested */));
function* thrower() {
	throw (a, b /* throw */);
	yield (a, b /* yield */);
	yield (a = b /* yield assignment */);
}
function r() {
	return (a, b /* return sequence */);
}
!(a || b /* unary */);

// A comment after the `)` of kept parentheses doesn't move into them
x || ((a, b) /* logical */);
x = a + ((b, c) /* binary */);
x = ((a, b) /* assignment */);
x || ((a = b) /* assignment in logical */);
x || ((a, b /* inside */) /* outside */);
x || (a, (b) /* operand */);
f(((a, b) /* argument */), c);

// Line comments stay in the parentheses of a binary return or throw argument
function returns() {
	return (
		aaaaaaaa && bbbbbbbbb // line
	);
	return (
		aaaaaaaa + bbbbbbbbb
		// own line
	);
	return (
		a && b /* block */ // line
	);
	return ((a && b) // nested
	);
	return (a && b /* block alone */);
	return (foo(a, b) // call
	);
}
function throws() {
	throw (
		a || b // line
	);
}
