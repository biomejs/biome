// RegExp constructor without a flags argument - no fix, it would need a new argument
RegExp("foo");
new RegExp("foo");
new RegExp("foo",);
new RegExp("😀");
new RegExp(("foo"));
globalThis.RegExp("foo");
new globalThis.RegExp("foo");
window.RegExp("foo");
new window.RegExp("foo");

// Patterns that are invalid with the u flag - should not be fixed
/{/;
/}/;
/]/;
/a{/;
/a{,5}/;
/\a/;
/\-/;
/\k/;
/[\d-z]/;
/(?=a)*/;
/\c1/;
/[\c1]/;
/\1/;
/\00/;
/(a)[\1]/;
/(a)(b)[\2]/;
/[\B]/;
/[\uD83D\uDE00-\uDE01]/;
/[😀-\uFFFF]/;
new RegExp("\\-", "g");
new RegExp("{", "g");

// Patterns whose meaning changes with the u flag - should not be fixed
/\p{L}/;
/\u{41}/;

// Dynamic pattern - should not be fixed
new RegExp(pattern, "g");

// Patterns that consume a half of a surrogate pair without the u flag - should not be fixed
/^.$/;
/[^\]]/;
/\D/;
/\S/;
/[\W]/;
/[😀]/;
/[a-\uFFFF]/;
/[\uD7FF-\uE000]/;
/😀+/;
/😀?a/;
/😀{2}/;

// Patterns that match other characters when ignoring case with the u flag - should not be fixed
/k/i;
/S/i;
/test/gimy;
/[a-z]/i;
/[J-L]/i;
/\w/i;
/[\w]/i;
/\ba/i;
/a\B/i;
/\x4b/i;
/\u0073/i;
/\u212A/i;
/å/i;
/ß/i;
/ω/i;
/𐐀/i;
new RegExp("k", "i");
new RegExp("\\w", "gi");

// Patterns that match the empty string inside a surrogate pair without the u flag - should not be fixed
/(?:)/;
/a*/;
/a?/g;
/a{0,2}/;
/\s*/;
/a|/;
/|a/;
/(a|b*)/;
/(?:a?)+/;
/\B/;
/(?!a)/;
/(?<!a)/;
/(?=a?)/;
/(?:a{0})b{00}/;
/(a)?\1/;
new RegExp("", "g");
new RegExp("a*", "g");

// Patterns that can match at the start of a surrogate pair when `lastIndex` is inside it - should not be fixed
/😀/g;
/😀/y;
/a|😀/g;
/(?=😀)/gy;
/(?<!b)(?:a|^)/g;
/a|^/g;
/^|$/y;
/\b|a/y;
new RegExp("😀", "g");

// Escaped flags - should not be fixed
new RegExp("k", "\x69");

// Patterns that match the same strings, but that the rule doesn't recognize - should not be fixed
/.+/s;
/\S+/;
/(?=a)/gy;
/^$/g;
/(?<a>a)\k<\u0061>/;
