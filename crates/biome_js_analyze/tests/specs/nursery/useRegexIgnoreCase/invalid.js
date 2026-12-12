/* should generate diagnostics */
/[a-zA-Z]/;
/[aA][aA][aA][aA][aA]/;
/[aA]/u;
/[aA]/v;
/\b0[xX][a-fA-F0-9]+\b/;
RegExp("[a-zA-Z]");
/[\q{a|A}]/v;

// The flag is inserted in order.
/[a-zA-Z]/gm;
/[a-zA-Z]/dgy;

// Other parts of the pattern don't depend on the case.
/^\s*[A-Za-z_][A-Za-z_0-9-]*\s*=\s*(?:\d+|\x2d)$/;
/[^a-zA-Z]/;
/[a-zA-Z\d]{2,}?/s;
/\w+[a-zA-Z]/;
/\D\S.[a-zA-Z]/;
/(?<=[aA])(?!_)(?<name>[bB])(?:-)/;
/(?m:[a-zA-Z])/;

// A backreference to text without letters.
/(['"])[a-zA-Z]*\1/;
/(?<quote>['"])[a-zA-Z]*\k<quote>/;
/(?:(?<quote>')|(?<quote>"))[a-zA-Z]*\k<quote>/;

// Letters that aren't ASCII.
/[äöüÄÖÜß]/;
/[\u00e9\xc9]/;
/[\u{e9}\u{c9}]/u;
/[\u4e00-\u9fa5a-zA-Z]/;
/[k\u212aK]/u;
/[a-zA-Z\u017f\u{212a}]/u;
/[😀aA]/;
/[😀aA]/u;

// Elements without a case.
/[\w\W][aA]/;
/[\w\W][aA]/u;
/[\wxX]|[aA]/;
/[\s\S]*[aA]/;

// Elements listed several times.
/[aaA]/;
/[a-zxA-Z]/;

// The removed parts touch each other.
/[a-fA-FxX]/;

// Dashes.
/[a-zA-Z-]/;
/[-a-zA-Z]/;
/[a-zA-Z-_]/;
/[\w-Aa]|[bB]/;

// The removal of a part keeps another one, to not change how the rest is parsed.
/[a-z_A-Z-~][bB]/;
/[A^a-zB-Z][bB]/;
/[-Aa-a]|[bB]/;

// Strings in character classes.
/[\q{a|A|b|B}]/v;
/[\q{0|12|}a-fA-F]/v;
/[a-f\q{A|B}A-F]/v;

// The `RegExp` constructor.
new RegExp("[a-zA-Z]");
new RegExp("[a-zA-Z]", "g");
new RegExp('[aA]', 'mu');
new RegExp('[a-yA-Y]', 'msg');
new RegExp(`[a-zA-Z]`, `g`);
new RegExp("\\d[a-zA-Z]\\\\[\\-aA]", "");
new RegExp(("[a-zA-Z]"), ("g"));
new RegExp(/* before */ "[a-zA-Z]" /* after */);
new RegExp(
	"[a-zA-Z]", // comment
);
new RegExp(
	"[a-zA-Z]" // comment
);
new RegExp(
	("[a-zA-Z]") // comment
);
new RegExp(
	"[a-zA-Z]" // comment
	,
);
globalThis.RegExp("[a-zA-Z]");
new window.RegExp("[a-zA-Z]");

// The source isn't read.
/[a-zA-Z]/.test(text);
text.replace(/[a-zA-Z]/g, "");
const pattern = /[a-zA-Z]/;
pattern.test(text);
const { length } = text.split(/[a-zA-Z]/);
object[/[a-zA-Z]/];
const condition = /[a-zA-Z]/ ? first : second;
condition.source;
const optional = custom ?? /[a-zA-Z]/;
optional.test(text);
