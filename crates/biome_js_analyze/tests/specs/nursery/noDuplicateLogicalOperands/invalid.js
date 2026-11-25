/* should generate diagnostics */
foo && foo;
foo || foo;
foo && bar && bar;
foo || bar || bar;
(foo) && (foo);
this && this;
(foo && bar) && bar;
if (isReady && isReady) {}
x = foo && foo // trailing comment is kept
x = !(foo && foo);
foo || bar && bar;

// Property reads
foo.bar && foo.bar;
foo.bar || foo.bar;
foo.bar.baz && foo.bar.baz;
foo && bar.baz && bar.baz;
this.foo && this.foo;
class Foo { #foo; method() { return this.#foo && this.#foo; } }
class Bar extends Baz { method() { return super.foo && super.foo; } }
foo[bar] && foo[bar];
foo["bar"] || foo.bar;
foo[0] && foo[0];
foo[0] && foo["0"];
foo["1"] && foo[1];
foo[0x10] && foo[16];
foo[1] && foo[1.0];
foo[1e3] && foo["1000"];
foo[true] && foo.true;
foo[null] || foo.null;
foo[0x10n] && foo[16n];
foo[1n] && foo["1"];
foo[1n] && foo[1];
foo[this] && foo[this];

// Comments that the fix would remove
foo /* keep */ && foo;
foo && /* keep */ foo;
foo && bar /* keep */ && bar;
foo && (foo /* keep */);
(foo /* keep */) && foo;
