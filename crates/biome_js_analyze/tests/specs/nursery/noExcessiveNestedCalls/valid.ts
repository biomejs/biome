/* should not generate diagnostics */
foo(bar(baz() as Qux));
foo<ReturnType<typeof bar>>(bar(baz()));
foo(bar(baz()!));
