// should generate diagnostics

interface Details {
	details: Record<string, string>;
}

declare class Task<T> extends Promise<T> {
	catch<TResult = never>(
		onrejected?: ((reason: unknown) => TResult | PromiseLike<TResult>) | null,
	): Task<T | TResult>;
}

declare function prime(): Task<Details>;

export async function loadOmitted(): Promise<Record<string, string>> {
	const got = await prime().catch();
	return got?.details ?? {};
}

export async function loadNullArg(): Promise<Record<string, string>> {
	const got = await prime().catch(null);
	return got?.details ?? {};
}

export async function loadUndefinedArg(): Promise<Record<string, string>> {
	const got = await prime().catch(undefined);
	return got?.details ?? {};
}
