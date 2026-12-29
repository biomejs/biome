// A `for...in` initializer keeps the parentheses around an `in` expression.
for (var a = (
	// biome-ignore format: test
	b  in  c
	// trailing
) in d);
for (var a = (
	// biome-ignore format: test
	b   in   c) in d);
for (var a = (/* biome-ignore format: test */ b   in   c /* trailing */) in d);
