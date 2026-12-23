/* should generate diagnostics */

function returnsAny(): any {
	return 0;
}

function returnsUnknown(): unknown {
	return 0;
}

const inferredAny = (text: string) => JSON.parse(text);

function returnsUnknownUnion(): unknown | number {
	return 0;
}
