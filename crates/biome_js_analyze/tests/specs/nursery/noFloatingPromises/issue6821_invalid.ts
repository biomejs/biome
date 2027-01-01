/* should generate diagnostics */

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
	element("a").toBeVisible();
	element("a").toBe("a");
}

interface BaseAssertion {
	toBeVisible(): void;
}
interface ChildAssertion extends BaseAssertion {
	toBeHidden(): void;
}
declare const child: Promisify<ChildAssertion>;
child.toBeVisible();
child.toBeHidden();

type Lazy<F> = F extends () => infer R ? () => Promise<R> : F;
declare const lazy: Lazy<() => void>;
lazy();

declare const callable: { label: string } & (() => Promise<void>);
callable();
