// A union prints the comments of a suppressed member outside of it.
type A = B | (/* biome-ignore format: test */ C  [ ] /* trailing */) | D;
type E =
	| B
	// biome-ignore format: test
	| (
		C  [ ] /* trailing */
	)
	| D;
