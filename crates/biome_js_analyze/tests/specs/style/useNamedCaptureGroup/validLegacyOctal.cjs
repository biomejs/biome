/* should not generate diagnostics */

// Known false negative: the pattern \x01(x) has a capture group, but strings with
// legacy octal escapes aren't decoded, so the rule skips them.
new RegExp("\01(x)");
