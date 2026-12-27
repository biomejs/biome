/* should generate diagnostics */
declare const text: string;
declare const pattern: string;

text.match(new RegExp("thing"));
text.match(RegExp("thing"));
text.match(new RegExp("thing", "i"));
text.match(new RegExp("thing", ""));
text.match(new RegExp(`${pattern}s`));
text.match(new RegExp);
text.match(new RegExp());
text.match(new globalThis.RegExp("thing"));
text.match((new RegExp("thing")));
text.match(new RegExp("thing") as RegExp);

// A flags argument replaces the flags of the pattern.
text.match(new RegExp(/thing/g, "i"));
text.match(new RegExp(pattern, "i"));

// Without a flags argument, the type of the pattern shows that there is no `g` flag.
text.match(new RegExp(pattern));
const stringPattern = "thing";
text.match(new RegExp(stringPattern));
const literal = /thing/;
text.match(new RegExp(literal));
const inner = new RegExp("thing", "i");
text.match(new RegExp(inner));
text.match(new RegExp(new RegExp(pattern)));

const constructed = new RegExp(pattern, "i");
text.match(constructed);

// Variables are followed to the regular expression that they hold.
const alias = constructed;
text.match(alias);
const fromPattern = new RegExp(pattern);
text.match(new RegExp(fromPattern));
const nested = new RegExp(fromPattern);
text.match(nested);
const literalAlias = literal;
text.match(new RegExp(literalAlias));

declare const union: "a" | "b";
text.match(new RegExp(union));

let reassignedString: string = "thing";
reassignedString = "other";
text.match(new RegExp(reassignedString));

function withParameter(parameter: string) {
	return text.match(new RegExp(parameter));
}

declare function build(): string;
const annotated: string = build();
text.match(new RegExp(annotated));

function withUnion(parameter: "a" | ("b" | `c${string}`)) {
	return text.match(new RegExp(parameter));
}
