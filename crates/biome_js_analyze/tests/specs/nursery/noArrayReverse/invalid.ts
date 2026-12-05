/* should generate diagnostics */

declare const array: unknown;

function f(foo: number[]) {
	return foo.reverse();
}
function h(foo: Array<string>) {
	return foo.reverse();
}
const reversed = (array as number[]).reverse();
