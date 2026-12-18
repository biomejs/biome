/* should generate diagnostics */
foo(bar(baz(qux())));
new Foo(new Bar(new Baz(new Qux())));
async function f() {
	await foo(await bar(await baz(await qux())));
}
foo?.(bar?.(baz?.(qux?.())));
foo(...bar(baz(qux())));
foo(condition ? bar(baz(qux())) : zed());
foo(class { field = bar(baz(qux(zed()))); });
foo(bar(baz(qux(zed(quux())))));
foo(bar(baz(qux()), zed(quux())));
foo([bar(baz(qux()))]);
foo({ value: bar(baz(qux())) });
foo(`${bar(baz(qux()))}`);
foo(bar(baz(x.qux())));
foo(bar(baz(qux().zed())));
foo(bar(baz(qux()().zed())));
foo(bar(baz(new (qux())())));
foo(bar(baz(qux()[zed()]())));
foo(bar(baz(new Qux())));
foo(bar(function () { return baz(qux(zed(quux()))); }));
foo(bar({ [baz(qux(zed()))]() {} }));
foo(bar({ get [baz(qux(zed()))]() { return 1; } }));
foo(bar({ set [baz(qux(zed()))](v) {} }));
async function g() {
	mergeReports(await pMap(
		await mergeWithFileConfigs(uniq(paths), inputOptions, configFiles),
		async ({files, options, prettierOptions}) => runEslint(files, buildConfig(options, prettierOptions), {isQuiet: options.quiet}),
	));
}
