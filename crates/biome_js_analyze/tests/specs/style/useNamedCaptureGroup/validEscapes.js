/* should not generate diagnostics */

// Escaped parentheses in a string: the pattern is \(x\), which has no capture group.
new RegExp("\\(x\\)");
new RegExp(`\\(x\\)`);
