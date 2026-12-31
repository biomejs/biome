declare const pending: Set<Promise<void>>;

async function run() {
	const [first, ...rest] = pending;
	first;
	rest[0];
	[...pending][0];
}
