/* should generate diagnostics */
const a = new Foo // comment
	<string>(sideEffect());
const b = new Foo // comment
	<string>;
const c = new Foo /* comment */
	<string>();
