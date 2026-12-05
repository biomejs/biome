/* should not generate diagnostics */

declare const array: number[];

function f(foo: Set<number>) {
	return foo.reverse();
}
function g(foo: string) {
	return foo.reverse();
}
const map: Map<string, number> = new Map();
const reversed = map.reverse();
array.reverse() as number[];
array!.reverse();
