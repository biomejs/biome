/* should generate diagnostics */
const a = new Foo<string>();
const b = new Map<string, number>();
const c = new Map <string, number> ();
const d = new Map< string, number >();
const e = new
	Foo<string>
	();
const f = new Foo/* comment */ <string> /* another */();
const g = new Foo</* comment */ string, /* another */ number>();
const h = (new Foo<string>());
const i = new Foo<string>;
const { j } = new Foo<string>();
const k /* after */ = new Foo<string>();

class Bar {
	a = new Foo<string>();
	[b] = new Foo<string>();
	[c + d] = new Foo<string>();
	accessor e = new Foo<string>();
	f? = new Foo<string>();
	accessor g? = new Foo<string>();
	constructor(a = new Foo<string>(), private b = new Foo<string>()) {}
}

function foo(a = new Foo<string>()) {}
function foo({ a } = new Foo<string>()) {}
function foo([a] = new Foo<string>()) {}
const fn = function (a = new Foo<string>()) {};
const arrow = (a = new Foo<string>()) => {};
const typed = new Float32Array<ArrayBuffer>(buffer);
