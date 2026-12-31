/* should not generate diagnostics */
const a = new Foo();
const b = new Foo<string>();
const c: Foo<string> = new Foo<string>();
const d: Foo = new Foo();
const e: Bar<string> = new Foo();
const f: Foo = new Foo<string>();
const g: Bar = new Foo<string>();
const h: Bar<string> = new Foo<string>();
const i: Foo<string> = Foo<string>();
const j: Foo<string> = Foo();
const k: Foo = Foo<string>();
const l: ns.Foo<string> = new ns.Foo();
const m: Foo<string> = new ns.Foo();
const n: Foo<string> = something;
const o: Foo<string> = new (class<T> {})();

class Foo {
	a = new Foo<string>();
	accessor b = new Foo<string>();
	c: Foo<string>;
}

function foo(a: Foo = new Foo<string>()) {}
function foo({ a }: Foo = new Foo<string>()) {}
function foo([a]: Foo = new Foo<string>()) {}
class A {
	constructor(a: Foo = new Foo<string>()) {}
}
const fn = function (a: Foo = new Foo<string>()) {};
const [p = new Foo<string>()] = [];

const typed1: Float32Array<ArrayBufferLike> = new Float32Array();
const typed2: Float64Array<ArrayBufferLike> = new Float64Array();
const typed3: Int8Array<ArrayBufferLike> = new Int8Array();
const typed4: Int16Array<ArrayBufferLike> = new Int16Array();
const typed5: Uint8Array<ArrayBufferLike> = new Uint8Array();
const typed6: Uint8ClampedArray<ArrayBufferLike> = new Uint8ClampedArray();
const typed7: BigInt64Array<ArrayBufferLike> = new BigInt64Array();
