/* should generate diagnostics */

const arrowReturningPromise = () => Promise.resolve(1);

const arrowWithParameter = (p: Promise<void>) => p;

const arrowWithTypeParameters = <T,>(value: T) => Promise.resolve(value);

const arrowWithInnerArrow = (value: number) =>
	[value].map(x => Promise.resolve(x));

const functionExpression = function (p: Promise<void>) {
	return p;
};

function functionDeclaration() {
	return new Promise<void>((resolve) => resolve());
}

function annotatedDeclaration(): Promise<number> {
	return Promise.resolve(1);
}

export function exportedDeclaration() {
	return Promise.resolve(1);
}

function returnsUnionOfPromises(flag: boolean) {
	return flag ? Promise.resolve(1) : Promise.resolve("one");
}

function sometimesPromise(flag: boolean) {
	return flag ? Promise.resolve(5) : 5;
}

class Test {
	method() {
		return Promise.resolve(1);
	}

	public static staticMethod() {
		return Promise.resolve(1);
	}

	public override overrideMethod() {
		return Promise.resolve(1);
	}

	public "quoted"() {
		return Promise.resolve(1);
	}

	catch() {
		return Promise.resolve(1);
	}

	property = () => Promise.resolve(1);
}

const object = {
	method() {
		return Promise.resolve(1);
	},
	property: function () {
		return Promise.resolve(1);
	},
};

function withComment() {
	// leading comment
	return Promise.resolve(1);
}

/** doc comment */
function withDocComment() {
	return Promise.resolve(1);
}

[1].map(
	(x) => Promise.resolve(x),
);

class Base {
	async foo() {
		return Promise.resolve(42);
	}
}

class Derived extends Base {
	override foo() {
		return Promise.resolve(2000);
	}
}

const arrowOnNewLine = (flag: boolean) =>
	flag
		? () => Promise.resolve(1)
		: () => Promise.resolve(2);

class PrivateMethods {
	#load() {
		return Promise.resolve(1);
	}
}

class ComputedLiteralName {
	["load"]() {
		return Promise.resolve(1);
	}
}
