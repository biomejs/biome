// An empty member doesn't remove the `;` that the next member needs
class A {
	a = 1;
	;
	[b] = 2
}
class B {
	a = 1
	/* y */;
	;
	[b] = 2
}
class C {
	a = 1;
	; // z
	[b] = 2
}
class D {
	a = 1;
	;
	*gen() {}
}
class E {
	a = 1;
	;
	b = 2
}
