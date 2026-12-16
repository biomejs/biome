// Comments in the parentheses of a default value stay in them.
function g(p = (
	// biome-ignore format: test
	a  +  b
	/* trailing */
)) {}
function g(p = (
	// biome-ignore format: test
	a  +  b
	// trailing
), q) {}
function g(p = (
	/* biome-ignore format: test */ a  +  b
	/* trailing */
)) {}
const { q = /* other */ (
	// biome-ignore format: test
	a  +  b) } = o;

// So do comments in the parentheses of a super class or an awaited expression.
class A extends (
	// biome-ignore format: test
	a  +  b
) {}
async function h() {
	await (
		// biome-ignore format: test
		a  +  b // trailing
	);
}
