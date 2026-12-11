// A comment before the `;` that separates a property from the next member
class A {
	x: string /* typed */;
	["y"]() {}
	declare z: number /* declared */;
	[key: string]: any;
	p: (A /* parenthesized type */);
	["q"]: string;
}

// An own-line comment before the `;` of a member leads the next member
declare class D {
	m(): void // one
	// two
	;
	n(): void;
}
