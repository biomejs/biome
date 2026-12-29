// The parentheses of the parent replace the source parentheses of the suppressed node.
function r() {
	return (
		// biome-ignore format: test
		a  +  b // trailing
	);
}
function t() {
	throw (
		// biome-ignore format: test
		a  +  b /* trailing */
	);
}
function* y() {
	yield (
		// biome-ignore format: test
		a  =  b // trailing
	);
	yield (/* biome-ignore format: test */ a  ,  b);
	yield ( // other
	/* biome-ignore format: test */ a  =  b);
}
!(
	// biome-ignore format: test
	c  ?  a  :  b /* trailing */
);
