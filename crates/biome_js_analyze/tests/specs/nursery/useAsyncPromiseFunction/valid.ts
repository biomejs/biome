/* should not generate diagnostics */

const nonPromiseArrow = (n: number) => n;

const asyncArrow = async () => Promise.resolve(1);

const asyncFunctionExpression = async function (p: Promise<void>) {
	return p;
};

async function asyncDeclaration() {
	return Promise.resolve(1);
}

function nonPromiseDeclaration(n: number) {
	return n;
}

function returnsVoid() {}

function* generator() {
	yield Promise.resolve(1);
}

function explicitUnion(flag: boolean): Promise<number> | number {
	return flag ? Promise.resolve(5) : 5;
}

function explicitUnionAlwaysNumber(): Promise<number> | number {
	return 5;
}

async function asyncReturningUnion(flag: boolean) {
	return flag ? Promise.resolve(5) : 5;
}

function returnsAny(): any {
	return 0;
}

function returnsUnknown(): unknown {
	return 0;
}

function returnsPromiseFactory() {
	return async () => Promise.resolve(1);
}

class Test {
	constructor() {
		return new Promise<void>((resolve) => resolve());
	}

	get getter() {
		return Promise.resolve(1);
	}

	set setter(p: Promise<void>) {}

	nonPromiseMethod() {
		return 0;
	}

	async asyncMethod() {
		return Promise.resolve(1);
	}

	*generatorMethod() {
		yield Promise.resolve(1);
	}
}

abstract class AbstractTest {
	abstract method(): Promise<number>;
}

const object = {
	get getter() {
		return Promise.resolve(1);
	},
	async asyncMethod() {
		return Promise.resolve(1);
	},
	nonPromiseMethod() {
		return 1;
	},
};

declare function declared(): Promise<void>;

interface ReadableStream {}
type Return = ReadableStream | Promise<void>;
declare const stream: ReadableStream;
const explicitAliasUnion = (flag: boolean): Return => {
	return flag ? stream : Promise.resolve();
};

function returnsPromiseLike(): PromiseLike<number> {
	return Promise.resolve(5);
}

class MyPromise<T> extends Promise<T> {}

function returnsPromiseSubclass(): MyPromise<void> {
	return new MyPromise<void>((resolve) => resolve());
}

class StaticAndInstanceA {
	static load() {
		return Promise.resolve(1);
	}
	load() {
		return 1;
	}
}

function unknownInUnion(value: unknown, flag: boolean) {
	return flag ? value : Promise.resolve(1);
}

const anyInUnion = (value: any, flag: boolean) =>
	flag ? value : Promise.resolve(1);

function annotatedUnionOfPromises(flag: boolean): Promise<number> | Promise<string> {
	return flag ? Promise.resolve(1) : Promise.resolve("one");
}

type Both = Promise<number> | Promise<string>;
const aliasUnionArrow = (flag: boolean): Both =>
	flag ? Promise.resolve(1) : Promise.resolve("one");
