// should not generate diagnostics

interface Details {
	details: Record<string, string>;
}

declare class Task<T> extends Promise<T> {
	catch<TResult = never>(
		onrejected?: ((reason: unknown) => TResult | PromiseLike<TResult>) | null,
	): Task<T | TResult>;
}

declare function prime(): Task<Details>;
declare function fallbackPromiseLike(): PromiseLike<null>;

export async function load(): Promise<Record<string, string>> {
	const got = await prime().catch(() => null);
	return got?.details ?? {};
}

export async function loadAsync(): Promise<Record<string, string>> {
	const got = await prime().catch(async () => null);
	return got?.details ?? {};
}

export async function loadPromiseLike(): Promise<Record<string, string>> {
	const got = await prime().catch(() => fallbackPromiseLike());
	return got?.details ?? {};
}
