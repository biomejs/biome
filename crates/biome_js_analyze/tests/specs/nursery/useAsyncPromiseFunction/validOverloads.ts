/* should not generate diagnostics */

function overloadedUnion(): Promise<number>;
function overloadedUnion(a: boolean): number;
function overloadedUnion(a?: boolean): Promise<number> | number {
	return Promise.resolve(5);
}

function overloadedUnknown(): number;
function overloadedUnknown(a: boolean): unknown;
function overloadedUnknown(a?: boolean): unknown | number {
	return Promise.resolve(5);
}

class Overloads {
	method(): Promise<number>;
	method(a: boolean): number;
	method(a?: boolean): Promise<number> | number {
		return a ? 5 : Promise.resolve(5);
	}
}
