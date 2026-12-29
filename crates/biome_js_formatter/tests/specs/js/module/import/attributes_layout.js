// A single `type` attribute stays on one line
import a1 from "./aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json" with { type: "json" };
import a2 from "a" with {
	type: "json" };
import a3 from "a" with { "type": "json", };
export * from "./aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json" with { type: "json" };

// Other attributes break when they don't fit or when a line break follows `{`
import b1 from "./aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json" with { foo: "bar" };
import b2 from "a" with {
	foo: "bar", };
import b3 from "a" with { foo: "bar",
	type: "json" };
import b4 from "a" with { type: "json" /* comment */ };

// Comments between `with` and `{`
import c1 from "a" /* before */ with /* after */ { type: "json" };
import c2 from "a" with /* after */
{ type: "json" };
import c3 from "a" with // line
{ type: "json" };
import c4 from "a" with
/* own line */ { type: "json" };
export * as c5 from "a" with // line
{ type: "json" };
import c6 from "a" with /* a */
/* b */ { type: "json" };

// Comments between a key and its value
import d1 from "a" with { type /* before */ : /* after */ "json" };
import d2 from "a" with { type:
	// comment
	"json" };
import d3 from "a" with { type:
	/* comment */
	"json" };
import d4 from "a" with { type: // comment
	"json" };
import d5 from "a" with { type // comment
	: "json" };
import d6 from "a" with { type:
	/* comment */ "json" };
import d7 from "a" with { type: "json", foo: /* comment */
	"bar" };
import d8 from "a" with { type: /* a */
	/* b */ "json" };
