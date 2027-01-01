/* should not generate diagnostics */

type Promisify<O> = {
	[K in keyof O]: O[K] extends (...args: infer A) => infer R
		? Promisify<O[K]> & ((...args: A) => Promise<R>)
		: O[K];
};

interface Assertion<T> {
	toBe(expected: T): void;
	toBeVisible(): void;
	not: Assertion<T>;
}

declare function element<T>(value: T): Promisify<Assertion<T>>;

async function run() {
	await element("a").toBeVisible();
	await element("a").toBe("a");
	// `not` isn't a function, so `Promisify` keeps it as a plain `Assertion`.
	element("a").not.toBeVisible();
}

declare const callable: { label: string } & (() => void);
callable();
