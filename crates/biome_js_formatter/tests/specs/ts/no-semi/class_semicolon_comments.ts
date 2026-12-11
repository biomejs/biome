// A comment before the `;` that separates a property from the next member
class A {
	x: string /* typed */;
	["y"]() {}
	declare z: number /* declared */;
	[key: string]: any;
	p: (A /* parenthesized type */);
	["q"]: string;
}
