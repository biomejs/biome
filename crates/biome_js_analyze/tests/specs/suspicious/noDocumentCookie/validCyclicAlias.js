/* should not generate diagnostics */
// Aliases that refer to each other must not overflow the stack.
var a = b;
var b = a;
a.cookie = "foo=bar";

var c = c;
c.cookie = "foo=bar";
