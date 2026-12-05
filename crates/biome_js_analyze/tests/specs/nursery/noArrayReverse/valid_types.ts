/* should not generate diagnostics */

declare function getSet(): Set<number>;
reversed = getSet().reverse();

declare function getText(): string;
reversed = getText().reverse();

class Stack {
	reverse() {
		return this;
	}
}
const stack = new Stack();
reversed = stack.reverse();

interface Reversible {
	reverse(): Reversible;
}
declare const reversible: Reversible;
reversed = reversible.reverse();

declare const maybeSet: Set<number> | undefined;
reversed = maybeSet?.reverse();

declare const setOrMap: Set<number> | Map<string, number>;
reversed = setOrMap.reverse();

reversed = (() => {}).reverse();

// Values whose type is unknown
declare const anything: any;
reversed = anything.reverse();

declare const unknownValue: unknown;
reversed = unknownValue.reverse();

function generic<T>(value: T) {
	return value.reverse();
}
