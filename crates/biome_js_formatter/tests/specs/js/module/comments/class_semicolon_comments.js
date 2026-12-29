// A comment before the `;` that separates a property from the next member
class A {
	x /* guard */;
	["y"]() {}
	get /* get */;
	set /* set */;
	static /* static */;
	q /* generator */;
	*gen() {}
	z = 1 /* initializer */;
	[computed] = 2
	w /* no semicolon */
	["v"]() {}
	u // line
	;
	["t"]() {}
	s /* without guard */;
	r() {}
}

// An own-line comment before the `;` leads the next member
class B {
	a // one
	// two
	;["b"]() {}
	c // three
	/* four */;
	d() {}
}
