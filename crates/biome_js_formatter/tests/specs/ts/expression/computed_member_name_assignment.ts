// Biome intentionally doesn't parenthesize assignments in computed keys.
const o = { [a = 1]: 2, [b = 1]() {}, get [c = 1]() {}, set [d = 1](v) {}, [(q = 1)]: 3 };
class C {
	[e = 1]: string;
	[f = 1]() {}
	static [g = 1] = 2;
	get [h = 1]() {}
	accessor [i = 1] = 1;
	[(r = 1)]: number;
}
interface I {
	[j = 1]: string;
	[k = 1](): void;
	[(s = 1)]: number;
}
type T = { [l = 1]: string; [m = 1](): void };
const { [n = 1]: x } = o;
declare class D {
	[p = 1]: string;
}
