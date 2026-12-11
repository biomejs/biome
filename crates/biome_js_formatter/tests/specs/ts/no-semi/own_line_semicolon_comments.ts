// Own-line comments before the `;` of a member or statement keep their order and lines
interface I {
	a: string
	/* y */; // z
	b: number
}
type T = {
	a: string
	/* y */; // z
	b: number
};
class A {
	a = 1
	/* y */; // z
	b = 2
}
function f() {
	"a"
	/* y */; // z
	"b"
}
a = 1
/* y */; // z
b = 2

// A block comment before the `;` doesn't join the next line comment
class B {
	b = 2
	/* y */;
	// l2
	c = 3
}
interface J {
	b: number
	/* y */;
	// l2
	c: number
}
type U = {
	b: number
	/* y */;
	// l2
	c: number
};
function g() {
	"a"
	/* c */;
	// d
	"b"
}
namespace N {
	let b = 2
	/* y */;
	// l2
	let c = 3
}
s = 2
/* y */;
// l2
t = 3

// An own-line comment after a line comment stays on its own line
interface K {
	a: string // l1
	/* b1 */;
	b: number
}
type V = {
	a: string // l1
	/* b1 */;
	b: number
};
class L {
	a: string // l1
	/* b1 */;
	b: number
}
function h() {
	"a" // l1
	/* b1 */;
	"b"
}
