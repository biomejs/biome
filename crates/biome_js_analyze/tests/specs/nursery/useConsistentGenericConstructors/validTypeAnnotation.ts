/* should not generate diagnostics */
const a = new Foo();
const b: Foo<string> = new Foo();
const c: Foo<string> = new Foo<string>();
const d: Foo = new Foo();
const e: Bar = new Foo<string>();
const f: Bar<string> = new Foo<string>();
const g: Foo<string> = Foo<string>();
const h: Foo<string> = Foo();
const i: Foo = Foo<string>();
const j = new (class C<T> {})<string>();
const k = new ns.Foo<string>();

class Foo {
	a: Foo<string> = new Foo();
	accessor b: Foo<string> = new Foo();
}

function foo(a: Foo<string> = new Foo()) {}
function foo({ a }: Foo<string> = new Foo()) {}
function foo([a]: Foo<string> = new Foo()) {}
class A {
	constructor(a: Foo<string> = new Foo()) {}
}
const fn = function (a: Foo<string> = new Foo()) {};
const [l = new Foo<string>()] = [];
function bar([m = new Foo<string>()]) {}
