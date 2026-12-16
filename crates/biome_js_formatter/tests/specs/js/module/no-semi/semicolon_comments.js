// Comments before the `;` print after it
a = b /* expression */;
foo() /* call */ // line
;
let v = 1 /* variable */;
debugger /* debugger */;
import x from "x" /* import */;
export { y } /* export */;
export default z /* default */;
loop: for (;;) {
	break loop /* break */;
	continue loop /* continue */
	;
}
function f() {
	return /* return */;
	throw error /* throw */;
}
do {} while (x) /* do while */;
if (a) b /* consequent */;
else c /* alternate */;
for (;;) x /* body */;
x = (a, b) /* sequence */;
assigned = (a = c /* nested assignment */);
fn = (a) => ((b) => {} /* arrow chain */);

// A multi-line block comment after an `if` consequent prints before the `else`
if (a) b /*
multi-line */;
else c;

// Comments on their own line before the `;` lead the next statement
a
// leads b
;b
c
/* first */ /* second */ ;[d]
e /* trails e */
// leads f
;f

// The empty line before the `;` or after it stays before the comments
a

// leads b
;b
c
// leads d
;

d

function g() {
	last()
	// trails the last statement
	;
}
switch (x) {
	case 1:
		last()
		// trails the case clause
		;
}

// Only an empty line right after a statement stays when empty statements follow
a; // first
;// second

b;
