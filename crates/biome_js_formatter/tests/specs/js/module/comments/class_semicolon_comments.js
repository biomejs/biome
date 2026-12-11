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
