/* should generate diagnostics */

// Nested min/max ternaries should simplify recursively to a single Math.min/Math.max call.
(udprun < fbprun ? udprun : fbprun) < rlprun
	? udprun < fbprun
		? udprun
		: fbprun
	: rlprun;

// Mixed nested min/max ternaries keep the inner ternary unflattened.
(a > b ? a : b) < c ? (a > b ? a : b) : c;

Math.min(a, b) < c ? Math.min(a, b) : c;
Math.max(a, b) > c ? Math.max(a, b) : c;

// Different Math methods are fixable without flattening.
Math.max(a, b) < c ? Math.max(a, b) : c;
Math.min(a, b) > c ? Math.min(a, b) : c;

// Both sides being the same Math method flatten together.
Math.min(a, b) < Math.min(c, d) ? Math.min(a, b) : Math.min(c, d);

// Comments on discarded commas or grouping parentheses keep the inner call nested.
Math.min(a, /* keep */ b) < c ? Math.min(a, /* keep */ b) : c;
(/* keep */ Math.min(a, b)) < c ? (/* keep */ Math.min(a, b)) : c;
(Math.min(a, b) /* keep */) < c ? (Math.min(a, b) /* keep */) : c;

// Line comments after ? and : preserve their terminating newline in the generated call.
Math.min(a, b) < c ? // keep
	Math.min(a, b) : c;
Math.max(a, b) < c ? c : // keep
	Math.max(a, b);

// Interior comments present only in the discarded branch are preserved.
Math.min(a, b) < c ? Math.min(a, /* keep */ b) : c;

// Distinct interior comments or parenthesized branch comments withhold the fix rather than dropping comments.
Math.min(a, /* cond */ b) < c ? Math.min(a, /* branch */ b) : c;
Math.min(a, b) < c ? (/* keep */ Math.min(a, b)) : c;
