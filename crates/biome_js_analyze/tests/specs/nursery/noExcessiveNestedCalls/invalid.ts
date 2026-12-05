/* should generate diagnostics */
foo(bar(baz(qux() as Zed)));
foo(bar(baz(qux()!)));
foo(bar(baz(qux() satisfies Zed)));
enum E { A = foo(bar(baz(qux()))) }
