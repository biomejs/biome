/* should not generate diagnostics */
/regexp/;
/[aA]/i;
/[aA]a/;
/[aAb]/;
/[aaaa]/;

/regexp/u;
/[aA]/iu;
/[aA]a/u;
/[aAb]/u;
/[aaaa]/u;
/\b[aA]/u;
/[a-zA-Z]/u;

/regexp/v;
/[aA]/iv;
/[aA]a/v;
/[aAb]/v;
/[aaaa]/v;
/\b[aA]/v;
/[a-zA-Z]/v;

/[a-zA-Z]/.source;

/\w\d+a/;
/\b0x[a-fA-F0-9]+\b/;
/[a-z]/;
/[]/;
/[^]/;
/[0-9]/;
/[\w]/;

// With the `u` or `v` flag, `k` and `s` also match characters that aren't ASCII.
/[kK]/u;
/[sS]/v;
/\w[aA]/u;
/\W[aA]/v;
/\B[aA]/u;
/[\w][aA]/u;

// The Greek and Cyrillic letters also match characters of other ranges.
/[α-ωΑ-Ω]/;
/[а-яА-Я]/;
/[À-ÖØ-öø-ÿ]/;

// Letters outside of the character class.
/[aA]é/;
/[aA]\x61/;
/[aA]\u0061/;
/[aA]\u{61}/u;
/[aA]\t\n\cAb/;
/[aA](?:b)/;

// A backreference ignores the case with the `i` flag.
/([aA])\1/;
/(?<name>[aA])\k<name>/;
/(?:(?<foo>[aA])|(?<foo>[bB]))\k<foo>/;
/(.)[aA]\1/;
/((\w))[aA]\1/;
/([^'])[aA]\1/;
/(\D)[aA]\1/;
/\1([aA])/;

// Escapes whose meaning depends on the rest of the pattern.
/[aA]\1/;
/[aA]\k<name>/;
/[\1aA]/;
/[\00aA]/;
/[\c_aA]/;
/[aA]\c/;
/[aA]\x1/;

// Flags that are limited to a group.
/(?i:[aA])/;
/(?-i:[aA])/;

// Unsupported syntax.
/[aA]\p{L}/u;
/[\p{L}aA]/u;
/[[a-z][A-Z]]/v;
/[[aA]--[b]]/v;
/[[aA]&&[aA]]/v;
/[\q{ab|AB}]/v;
/[\ud83d\ude00aA]/u;

// Removing a part would change how the rest is parsed.
/[a-z_A-Z-~]/;
/[A^a-a]/;
/[\d-Aa-a]/;
/[\0A1a-a]/;
/[&A&a-a]/v;

// The flags or the pattern aren't known.
new RegExp("[a-zA-Z]", flags);
new RegExp("[a-zA-Z]", "i");
new RegExp("[a-zA-Z]", "uv");
new RegExp("[a-zA-Z]", "z");
new RegExp("[a-zA-Z]", ...flags);
new RegExp(...args);
new RegExp(`[a-zA-Z]${text}`);
new RegExp(String.raw`[a-zA-Z]`);
new RegExp("[a-zA-Z]\n");
new RegExp("[a\u0041]");
new RegExp("[a-zA-Z]" + text);
new RegExp();
new RegExp;
new Other("[a-zA-Z]");
function shadowed(RegExp) {
	return new RegExp("[a-zA-Z]");
}

// The source is used in another regular expression or a string.
new RegExp("[a-zA-Z]").source;
(/[a-zA-Z]/)["source"];
new RegExp(/[a-zA-Z]/, "g");
const { source } = /[a-zA-Z]/;
const part = /[a-zA-Z]/;
new RegExp(`^${part.source}$`);
const copied = /[a-zA-Z]/;
new RegExp(copied, "g");
let assigned;
assigned = /[a-zA-Z]/;
new RegExp(assigned.source);
let source2;
({ source: source2 } = /[a-zA-Z]/);
const original = /[a-zA-Z]/;
const alias = original;
new RegExp(alias.source);
let first, second;
first = second = /[a-zA-Z]/;
second = first;
new RegExp(first.source);
(first = /[a-zA-Z]/).source;
const fallback = custom ?? /[a-zA-Z]/;
new RegExp(fallback.source, "g");
const chosen = condition ? /[a-zA-Z]/ : /[0-9]/;
chosen.source;
(custom || (condition ? /[0-9]/ : /[a-zA-Z]/)).source;
