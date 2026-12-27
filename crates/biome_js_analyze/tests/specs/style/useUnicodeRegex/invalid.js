// Regex literals without u/v flag
/foo/;
/bar/i;
/baz/gi;
/qux/gim;
/text/gimy;

// Unicode patterns WITHOUT u/v flag - this is the problem!
/😀/;
/café/i;

// RegExp constructor with non-unicode flags
RegExp("foo", "");
RegExp("foo", "g");
RegExp("foo", "gi");
RegExp("foo", "gim");
RegExp("foo", "gimy");
new RegExp("foo", "");
new RegExp("foo", "i");
new RegExp("foo", "gi");
new RegExp("foo", "gimy");

// Single quotes - should preserve quote style in fix
new RegExp("foo", 'gi');
RegExp("foo", 'gim');

// Unicode in RegExp constructor WITHOUT u/v flag
new RegExp("😀", "");

// Parenthesized pattern
new RegExp(("foo"), "gi");

// globalThis.RegExp
globalThis.RegExp("foo", "gi");
new globalThis.RegExp("foo", "gi");

// window.RegExp (browser)
window.RegExp("foo", "gi");
new window.RegExp("foo", "gi");

// Trivia preservation in constructor flags
new RegExp("foo", /* leading */ "gi" /* trailing */);

// Patterns that stay valid with the u flag - should be fixed
/a{2}/;
/a{1,}b{1,3}?/g;
/[\d-]/;
/[-\w]/;
/[a-z\-]/;
/(a)\1/;
/(?<n>a)\k<n>/;
/\k<n>(?<n>a)/;
/\cA\x41\u0041\0/;
/[\w\s\b]/;
/(?=a)b/;
/(?<!a)b/;
/\/\.\*/;
new RegExp("\\d+", "g");
// An escaped backslash followed by a digit is not a legacy octal escape
new RegExp("\\1(a)", "g");

// Patterns that match the same strings with the u flag - should be fixed
/[\da-z]/;
/[\w-]/g;
/\bfoo\b/;
/k/;
/s/g;
/[a-j]/i;
/[\d\s]/i;
/\x41/i;
/(a)\1/i;
/(?<kelvins>a)\k<kelvins>/i;
/(?:😀)+/;
/^$/;
/^\s*$/;
/^\s+|\s+$/g;
/(?:a|b)+/;
/a*b/;
/(?=a)/;
/\b/;
/a/gy;
/\bfoo\b/g;
/(?=a)b/y;
/a{10}/;
new RegExp("[a-j]", "gi");
new RegExp("^$", "m");
