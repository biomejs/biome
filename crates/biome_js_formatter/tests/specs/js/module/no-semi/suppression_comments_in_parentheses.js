// Comments after a suppressed node stay in its parentheses.
!(
	// biome-ignore format: test
	a   ||  b /* trailing */
);
-(
	// biome-ignore format: test
	a   ||  b /* trailing */
);
typeof (
	// biome-ignore format: test
	a   ||  b /* trailing */
);
(/* biome-ignore format: test */ a  +  b /* trailing */) * c;
foo();
(
	// biome-ignore format: test
	a  /* trailing */
).b;
a = (/* biome-ignore format: test */ b  ,  c /* trailing */);
const u = (/* biome-ignore format: test */ a  =  b /* trailing */);
function f() {
	return (/* biome-ignore format: test */ a  ,  b /* trailing */);
}
foo();
(a /* biome-ignore format: test */).c;
foo();
(a.b /* biome-ignore format: test */).c;
foo()
;( // other
/* biome-ignore format: test */ a  +  b /* trailing */);

// The comment stays in the parentheses that the node prints, unless it's on its own line.
(/* biome-ignore format: test */ function  ()  {}).call( a );
(
	// biome-ignore format: test
	function  ()  {}
).call( a );
foo();
(/* biome-ignore format: test */ a  =  b);

// Default values keep the comments in parentheses.
function g(p = (
	// biome-ignore format: test
	a  +  b
)) {}
const { q = (
	// biome-ignore format: test
	a  +  b
) } = o;
({ q = (
	// biome-ignore format: test
	f( a )
) } = o);

// Comments after the source `)` don't keep the parentheses.
(
	// biome-ignore format: test
	a  +  b
) /* other */ .c();

// Comments after a `(` that the suppressed expression prints print once.
x = ( // other
	/* biome-ignore format: test */ a  +  b) ?? y;
let w = (( // other
	/* biome-ignore format: test */ a  +  b), d);
x = ( // other
	/* biome-ignore format: test */ a  +  b).c;
