/* should generate diagnostics */
const a: Foo<string> = new Foo();
const b: Map<string, number> = new Map();
const c: Map <string, number> = new Map();
const d: Map< string, number > = new Map();
const e: Map<string, number> = new Map ();
const f: Foo<number> = new Foo;
const g: Foo<string> = new
	Foo
	();
const h: Foo/* comment */ <string> = new Foo /* another */();
const i: Foo<string> = (new Foo());
const j: (Foo<string>) = new Foo();
const k: Foo<string> /* after */ = new Foo();
const l: Foo<string> = new Foo // line
;
const m: Foo</* inner */ string> = new Foo();
const o: Foo<string> = new Foo /* callee */();

class Bar {
	a: Foo<string> = new Foo();
	[b]: Foo<string> = new Foo();
	accessor c: Foo<string> = new Foo();
	accessor [d]: Foo<string> = new Foo();
	e?: Foo<string> = new Foo();
	constructor(a: Foo<string> = new Foo(), private b: Foo<string> = new Foo()) {}
}

function foo(a: Foo<string> = new Foo()) {}
function foo({ a }: Foo<string> = new Foo()) {}
function foo([a]: Foo<string> = new Foo()) {}
const fn = function (a: Foo<string> = new Foo()) {};
const arrow = (a: Foo<string> = new Foo()) => {};

class Float32Array<T> {}
const shadowed: Float32Array<ArrayBufferLike> = new Float32Array();
