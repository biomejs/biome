/* should not generate diagnostics */
foo && bar;
foo || bar;

// Repeats that aren't next to each other
foo && bar && foo;
foo && (foo && bar);
foo && bar || bar;

foo ?? foo;

// Expressions that could give a different result when run twice
getValue() && getValue();
getValue() || getValue();
foo.bar() && foo.bar();
foo + bar && foo + bar;
async function f() { await foo && await foo; }
foo++ && foo++;
(foo = bar) && (foo = bar);
(bar(), foo) && foo;
foo[bar()] && foo[bar()];
foo[bar + baz] || foo[bar + baz];
foo[bar.baz] && foo[bar.baz];
new Foo() && new Foo();

// Optional chaining
foo?.bar && foo?.bar;
foo?.[bar] || foo?.[bar];
foo?.bar.baz && foo?.bar.baz;
(foo?.bar).baz && (foo?.bar).baz;

// Template literal keys
foo[`bar`] || foo.bar;

// Literals
true && true;
0 || 0;
"foo" && "foo";

// Different property keys
foo.bar && foo.baz;
foo[bar] && foo.bar;
foo["bar"] && foo[bar];
foo[1] && foo[2];
foo[1] && foo["01"];
foo[1] && foo["+1"];
foo[1n] && foo[2n];
foo[0x1000000000000081] && foo[1152921504606846976];
foo[true] && foo.false;
foo.bar && bar.bar;
this.foo && foo;
