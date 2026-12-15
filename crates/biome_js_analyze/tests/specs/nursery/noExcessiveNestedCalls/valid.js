/* should not generate diagnostics */
foo();
foo(bar(baz()));
foo(bar(), baz(), qux());
query().filter().map().toArray();
foo()[bar()]().baz();
foo(() => bar(baz(qux())));
foo(bar(function () { return baz(qux(zed())); }));
foo(bar({ method() { return baz(qux(zed())); } }));
foo(bar({ get value() { return baz(qux(zed())); } }));
foo(bar({ set value(v) { baz(qux(zed(v))); } }));
foo(bar(class { field = baz(qux()); }));
foo(bar(class { static { baz(qux()); } }));
foo(bar(class extends baz(qux(zed())) {}));
new Foo(new Bar(new Baz()));
async function f() {
	await foo(await bar(await baz()));
}
foo?.(bar?.(baz?.()));
foo(...bar(baz()));
foo(condition ? bar(baz()) : qux());
foo(bar(baz)(qux()));
foo(bar(tag`${baz()}`));
import(foo(bar(baz())));
foo(bar(baz(x.qux)));
foo(bar({ method(a = baz(qux(zed()))) {} }));
foo(bar({ set value(v = baz(qux(zed()))) {} }));
foo(bar(function (a = baz(qux(zed()))) {}));
