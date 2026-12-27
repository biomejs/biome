/* should generate diagnostics */
(foo as boolean) && (foo as boolean);
(foo as Foo) && (foo as Bar);
foo && (foo as Foo);
(<boolean>foo) && (<boolean>foo);
foo! || foo!;
foo! && foo;
foo && foo!;
(foo satisfies boolean) && (foo satisfies boolean);
foo && (foo satisfies Foo);
foo[bar as string] && foo[bar];
