/* should generate diagnostics */

const outer = "outer";

function letDeclaration(text) {
	try {
		let name = text.toUpperCase();
		console.log(name);
	} catch (error) {
		throw error;
	}
}

function usingDeclaration() {
	try {
		using resource = getResource();
		console.log(resource);
	} catch (error) {
		throw error;
	}
}

function classDeclaration() {
	try {
		class Name {}
		console.log(new Name());
	} catch (error) {
		throw error;
	}
}

function functionDeclaration() {
	try {
		function name() {}
		name();
	} catch (error) {
		throw error;
	}
}

function destructuring(options) {
	try {
		const { name, ...rest } = options;
		console.log(name, rest);
	} catch (error) {
		throw error;
	}
}

function comments(text) {
	// before try
	try {
		// before declaration
		const name = text.toUpperCase(); // after declaration
		console.log(name);
	} catch (error) {
		throw error;
	} // after catch
	return text;
}

switch (value) {
	case 1:
		try {
			const name = value.toString();
			console.log(name);
		} catch (error) {
			throw error;
		}
		break;
}

function varDeclaration(text) {
	try {
		var name = text.toUpperCase();
		console.log(name);
	} catch (error) {
		throw error;
	}
	return name;
}

function nestedDeclaration(text) {
	try {
		if (text) {
			const name = text.toUpperCase();
			console.log(name);
		}
	} catch (error) {
		throw error;
	}
}

function sameNameInNestedScopes(text, items) {
	const names = items.map((name) => name.trim());
	{
		const name = "nested";
		console.log(name);
	}
	try {
		const name = text.toUpperCase();
		console.log(name, names);
	} catch (error) {
		throw error;
	}
}

function sameNameAsProperty(user) {
	console.log(user.name, { name: 1 });
	try {
		const name = user.name;
		console.log(name);
	} catch (error) {
		throw error;
	}
}

function sameNameAsLoopVariable(names) {
	for (const name of names) {
		try {
			const name = "inner";
			console.log(name);
		} catch (error) {
			throw error;
		}
	}
}

function sameNameAsUnusedOuterVariable() {
	try {
		const outer = "inner";
		console.log(outer);
	} catch (error) {
		throw error;
	}
}

function sameNameAsFunction(node) {
	try {
		const sameNameAsFunction = node.children;
		console.log(sameNameAsFunction);
	} catch (error) {
		throw error;
	}
}

function sameNameInDefaultParameter(id, map = (name) => name, fallback = outer) {
	try {
		const name = map(id);
		const outer = fallback;
		console.log(name, outer);
	} catch (error) {
		throw error;
	}
}

function finallyClause(text) {
	const name = text.trim();
	try {
		const name = text.toUpperCase();
		console.log(name);
	} catch (error) {
		throw error;
	} finally {
		console.log(name);
	}
}
