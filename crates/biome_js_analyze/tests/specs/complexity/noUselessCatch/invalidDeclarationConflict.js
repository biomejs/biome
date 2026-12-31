/* should generate diagnostics */

const outer = "outer";

function helper() {}

function declaredInSameScope(text) {
	const name = text.trim();
	try {
		const name = text.toUpperCase();
		console.log(name);
	} catch (error) {
		throw error;
	}
	return name;
}

function declaredAsParameter(name) {
	try {
		const name = "inner";
		console.log(name);
	} catch (error) {
		throw error;
	}
}

function declaredAsCatchParameter() {
	try {
		run();
	} catch (name) {
		try {
			const name = "inner";
			console.log(name);
		} catch (error) {
			throw error;
		}
	}
}

function declaredWithVarInNestedBlock(text) {
	if (text) {
		var name = text;
	}
	try {
		const name = text.toUpperCase();
		console.log(name);
	} catch (error) {
		throw error;
	}
}

function declaredWithVarInDeeperBlock(text) {
	if (text) {
		{
			var name = text;
		}
		try {
			const name = text.toUpperCase();
			console.log(name);
		} catch (error) {
			throw error;
		}
	}
}

function outerVariableUsedBefore() {
	console.log(outer);
	try {
		const outer = "inner";
		console.log(outer);
	} catch (error) {
		throw error;
	}
}

function outerVariableUsedAfter() {
	try {
		const outer = "inner";
		console.log(outer);
	} catch (error) {
		throw error;
	}
	return outer;
}

function outerVariableUsedInClosure() {
	const read = () => outer;
	try {
		const outer = "inner";
		console.log(outer);
	} catch (error) {
		throw error;
	}
	return read;
}

function outerVariableUsedInOtherCase(value) {
	switch (value) {
		case 1:
			try {
				const outer = "inner";
				console.log(outer);
			} catch (error) {
				throw error;
			}
			break;
		case 2:
			console.log(outer);
	}
}

function undeclaredVariableUsed() {
	console.log(undeclared);
	try {
		const undeclared = "inner";
		console.log(undeclared);
	} catch (error) {
		throw error;
	}
}

function classDeclaration() {
	class Name {}
	try {
		class Name {}
		console.log(new Name());
	} catch (error) {
		throw error;
	}
	return Name;
}

function functionDeclaration() {
	helper();
	try {
		function helper() {}
		helper();
	} catch (error) {
		throw error;
	}
}

function destructuring(options) {
	const rest = options.rest;
	try {
		const { name, ...rest } = options;
		console.log(name, rest);
	} catch (error) {
		throw error;
	}
	return rest;
}
