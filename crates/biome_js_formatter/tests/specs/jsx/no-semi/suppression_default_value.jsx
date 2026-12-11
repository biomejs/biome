({ a: b = (
	// biome-ignore format: test
	<div   a="1" />
) } = c);
const { b =
	// biome-ignore format: test
	<div   a="1" /> } = c;
const { d = (
	// biome-ignore format: test
	<div   a="1" /> /* trailing */
) } = c;
function g(a = (
	// biome-ignore format: test
	<div   a="1" /> // trailing
)) {}
