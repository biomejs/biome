/* should generate diagnostics */

const arrayGeneric: Array<"foo" | "bar"> = ["foo", "bar"];
const arrayShorthand: string[] = ["foo", "bar"];
const arrayParenthesized: (string | number)[] = ["foo", "bar"];
const readonlyGeneric: ReadonlyArray<string> = ["foo", "bar"];
const readonlyShorthand: readonly string[] = ["foo", "bar"];
const readonlyParenthesized: readonly (string | number)[] = ["foo", "bar"];
type Items = string[];
const alias: Items = ["foo", "bar"];
const tuple: [string, string] = ["foo", "bar"];
const commentInArray: string /* comment */ [] = ["foo", "bar"];
const commentInReadonly: readonly /* comment */ string[] = ["foo", "bar"];
const commentInGeneric: Array /* comment */ <string> = ["foo", "bar"];

for (let i = 0; i < 3; i++) {
	arrayGeneric.includes(someString);
	arrayShorthand.includes(someString);
	arrayParenthesized.includes(someString);
	readonlyGeneric.includes(someString);
	readonlyShorthand.includes(someString);
	readonlyParenthesized.includes(someString);
	alias.includes(someString);
	tuple.includes(someString);
	commentInArray.includes(someString);
	commentInReadonly.includes(someString);
	commentInGeneric.includes(someString);
}

const withLength: string[] = ["a", "b"];
const length = withLength.length;
function has(value) {
	return withLength.includes(value);
}

const items = [1, 2, 3];
function checkCast() {
	const sliced = (items as number[]).slice(1);
	for (const c of [1, 2]) {
		if (sliced.includes(c)) console.log(c);
	}
}

const parenthesizedType: (string[]) = ["a"];
const assertedItems = ["a" as const, "b" as const];
for (const item of assertedItems) {
	parenthesizedType.includes(item);
	assertedItems.includes(item);
}

// The fix isn't offered because `ReadonlySet` refers to a local type.
function localReadonlySet<ReadonlySet>(value: ReadonlySet) {
	const list: readonly unknown[] = [1];
	return () => list.includes(value);
}
