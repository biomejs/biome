/* should not generate diagnostics */
let pattern = "thing";
pattern = /thing/g;
"something".match(new RegExp(pattern));

let literal = /thing/;
literal = /thing/g;
"something".match(new RegExp(literal));

function withDefault(parameter = "thing") {
	return "something".match(new RegExp(parameter));
}
withDefault(/thing/g);

const alias = pattern;
"something".match(new RegExp(alias));
"something".match(new RegExp(pattern || "thing"));

const state = { pattern: "" };
state.pattern = /thing/g;
"something".match(new RegExp(state.pattern));

class Searcher {
	pattern = "";
	constructor(pattern) {
		this.pattern = pattern;
	}
	search() {
		return "something".match(new RegExp(this.pattern));
	}
}

let getPattern = () => "thing";
getPattern = () => /thing/g;
"something".match(new RegExp(getPattern()));

const list = ["thing"];
list.push(/thing/g);
for (const item of list) {
	"something".match(new RegExp(item));
}
