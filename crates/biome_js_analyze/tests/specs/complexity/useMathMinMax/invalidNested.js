/* should generate diagnostics */

// Nested min/max ternaries should simplify recursively to a single Math.min/Math.max call.
(udprun < fbprun ? udprun : fbprun) < rlprun
	? udprun < fbprun
		? udprun
		: fbprun
	: rlprun;

Math.min(a, b) < c ? Math.min(a, b) : c;
Math.max(a, b) > c ? Math.max(a, b) : c;

// Different Math methods are fixable without flattening.
Math.max(a, b) < c ? Math.max(a, b) : c;
Math.min(a, b) > c ? Math.min(a, b) : c;

// Both sides being the same Math method flatten together.
Math.min(a, b) < Math.min(c, d) ? Math.min(a, b) : Math.min(c, d);
