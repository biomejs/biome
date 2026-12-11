// Comments before the `;` of a class member print after it
class A {
	property = 1 /* property */;
	declared: string /* declared */;
	method() /* method */;
	withReturnType(): void /* method with return type */;
	constructor() /* constructor */;
}

// A comment before the `;` of an overload, but not after its return type, moves
declare function f(a) /* parameters */;
declare function g(a): void /* return type */;
export declare function h(a): void /* exported */;

// Trailing comments of an interface member print after the separator
interface I {
	method() /* method */;
	withReturnType(): void /* method with return type */;
	property: string /* property */;
	withoutSeparator: string /* without separator */
	last() // line
}

// An exported type alias prints the comment after the `;`
type A = B /* type alias */;
export type C = D /* exported type alias */;
let union: E | F /* union */;

// A comment in removed parentheses that end a statement prints after the `;`
let parenthesized: (A /* parenthesized type */);
let cast = (z as B /* as */);
let assertion = <T>(v /* type assertion */);
class K {
	p: (A /* property type */);
	q = (r /* property */)
}

// An own-line comment before the `;` of a member leads the next member
declare class D {
	m(): void // one
	// two
	;
	n(): void;
}
abstract class E {
	abstract m() // one
	// two
	;
	n(): void {}
}
