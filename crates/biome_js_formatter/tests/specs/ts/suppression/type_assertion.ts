// A type assertion keeps the comments in the parentheses of its expression.
let y = <T>(
	// biome-ignore format: test
	a  ,  b);
let z = <T>(/* biome-ignore format: test */ a  ,  b /* trailing */);
