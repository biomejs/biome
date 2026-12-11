function r() {
	return (
		// biome-ignore format: test
		<div   a="1" /> // trailing
	);
}
const x = cond ? (
	// biome-ignore format: test
	<div   a="1" /> /* trailing */
) : null;
