/* should not generate diagnostics */
declare const text: string;
declare const pattern: string;
declare const flags: string;
declare const unknownPattern: any;
declare const regex: RegExp;
declare const stringOrRegex: string | RegExp;
declare const args: [string, string];
declare function tag(strings: TemplateStringsArray): string;

text.match(new RegExp("thing", "g"));
text.match(RegExp("thing", "gi"));
text.match(new RegExp(pattern, "g"));
text.match(new RegExp(new RegExp("thing", "g")));
text.match(new globalThis.RegExp("thing", "g"));

const globalLiteral = /thing/g;
text.match(new RegExp(globalLiteral));

const constructed = new RegExp(pattern, "g");
text.match(constructed);

// Flags that can't be known without running the code.
text.match(new RegExp(pattern, flags));
text.match(new RegExp(unknownPattern));
text.match(new RegExp(regex));
text.match(new RegExp(stringOrRegex));
text.match(new RegExp(...args));
text.match(new RegExp("thing", ...args));
text.match(new RegExp(tag`thing`));
text.match(new RegExp("thing", tag`i`));
text.match(regex);

let reassigned = new RegExp("thing");
reassigned = new RegExp("thing", "g");
text.match(reassigned);

let destructured = new RegExp("thing");
[destructured] = [/thing/g];
text.match(destructured);

let reassignedPattern = /thing/;
reassignedPattern = /thing/g;
text.match(new RegExp(reassignedPattern));

const { source } = new RegExp("thing");
text.match(source);

const { source: renamed } = new RegExp("thing");
text.match(renamed);

function withParameter(parameter = new RegExp("thing")) {
	return text.match(parameter);
}

function shadowed(RegExp: new (pattern: string) => any) {
	return text.match(new RegExp("thing"));
}

const matcher = { match: (_: RegExp) => {} };
matcher.match(new RegExp("thing"));

const globalAlias = constructed;
text.match(globalAlias);
const fromGlobal = new RegExp(globalAlias);
text.match(new RegExp(fromGlobal));

const first: any = second;
const second: any = first;
text.match(new RegExp(first));
text.match(first);

// The inferred type isn't enough to tell that a pattern is a string.
interface Options {
	pattern?: string | RegExp;
}
function merge(options: Options) {
	const config = { pattern: "thing", ...options };
	return text.match(new RegExp(config.pattern));
}

declare function overloaded(value: string): string;
declare function overloaded(value: RegExp): RegExp;
text.match(new RegExp(overloaded(/thing/g)));

function generic<T = string>(value?: T): T {
	return value!;
}
text.match(new RegExp(generic(/thing/g)));

const overloadResult = overloaded(/thing/g);
type OverloadResult = typeof overloadResult;
function withTypeof(parameter: typeof overloadResult, alias: OverloadResult) {
	text.match(new RegExp(parameter));
	text.match(new RegExp(alias));
}

function withMixedUnion(parameter: string | RegExp | (string | RegExp)) {
	return text.match(new RegExp(parameter));
}

class Matcher {
	static pattern = /thing/g;
	pattern = "thing";
	static match() {
		return text.match(new RegExp(this.pattern));
	}
}

const annotatedGlobal: string = /thing/g as any;
text.match(new RegExp(annotatedGlobal));

// Only `const` variables always hold the value they are declared with.
export let exported = new RegExp("thing");
text.match(exported);

namespace Exports {
	export let regex = new RegExp("thing");
	export function match() {
		return text.match(regex);
	}
}
Exports.regex = /thing/g;

function redeclared(regex: any) {
	if (!regex) {
		var regex: any = new RegExp("thing");
	}
	return text.match(regex);
}
