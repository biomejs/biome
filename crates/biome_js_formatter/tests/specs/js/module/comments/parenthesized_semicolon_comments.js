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
function r() {
	return (a, b /* return sequence */);
}
!(a || b /* unary */);
