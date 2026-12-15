/* should not generate diagnostics */
import { unresolved } from "unresolved-module";

function updateKey(x: { a: number }, y: any) {
	x[y++];
	x[++y];
	x[(y--)];
}

function typedAccess(x: { a: number }) {
	x.a;
	x["a"];
}

function optionalTypedAccess(x?: { a: number }) {
	x?.a;
	x?.["a"];
}

function stringKey(x: { a: number }, y: string) {
	x[y];
}

function optionalStringKey(x: { a: number } | undefined, y: string) {
	x?.[y];
}

function literalKeys(x: string[]) {
	x[1];
	x[-1];
}

function unknownValue(x: unknown) {
	if (typeof x === "object" && x !== null && "a" in x) {
		x.a;
	}
}

function typedAssignment(x: { a: number }) {
	x.a = 1;
	x["a"] = 1;
}

namespace FG {
	export interface A {}
}

class B implements FG.A {}

interface I extends FG.A {}

declare const anyValue: any;

// Passing or assigning `any` without accessing its members.
const copy = anyValue;
console.log(anyValue);

// Values whose type can't be determined aren't reported.
unresolved.a.b;
unresolved().a;
