// Test case: Direct property assignment on a parameter
function directPropertyAssignment(param) {
	param.key = "value"; // Should trigger a diagnostic
}

// Test case: Nested property assignment on a parameter
function nestedPropertyAssignment(param) {
	param.nested.key = "value"; // Should trigger a diagnostic
}

// Test case: Property assignment inside a loop
function propertyAssignmentInLoop(param) {
	for (let i = 0; i < 5; i++) {
		param.key = i; // Should trigger a diagnostic
	}
}

// Test case: Property assignment inside a conditional block
function propertyAssignmentInConditional(param) {
	if (param.condition) {
		param.key = "value"; // Should trigger a diagnostic
	}
}

// Test case: Property assignment using a computed property
function computedPropertyAssignment(param) {
	param["key"] = "value"; // Should trigger a diagnostic
}

// Test case: Property assignment via a function call
function assignProperty(param) {
	param.key = "mutatedValue"; // Mutates the parameter by assigning a property
}

function propertyAssignmentViaFunction(param) {
	assignProperty(param); // Should trigger a diagnostic if `assignProperty` mutates `param`
}

// Test case: Property assignment with a postfix increment
function propertyPostfixIncrement(param) {
	param.count++; // Should trigger a diagnostic
}

// Test case: Property assignment with a prefix decrement
function propertyPrefixDecrement(param) {
	--param.count; // Should trigger a diagnostic
}

// Test case: Property assignment on a destructured parameter
function destructuredPropertyAssignment({ a, b: [c], ...rest }) {
	a.key = "value"; // Should trigger a diagnostic
	c["key"] = "value"; // Should trigger a diagnostic
	rest.key = "value"; // Should trigger a diagnostic
}

// Test case: Property assignment on a parameter destructured from a rest parameter
function destructuredRestPropertyAssignment(...[a]) {
	a.key = "value"; // Should trigger a diagnostic
}

// Test case: Each assignment is reported once, even when its statement reads the parameter again
function propertyAssignmentReadingParam(param, { a }) {
	param.key = param.key + 1; // Should trigger one diagnostic
	param.key = param.key + param.other; // Should trigger one diagnostic
	param.nested.key = param; // Should trigger one diagnostic
	param[param.index] = param.key; // Should trigger one diagnostic
	param.key += param.other; // Should trigger one diagnostic
	param.key = ((param) => param.other)(1); // Should trigger one diagnostic
	a.key = a.key + 1; // Should trigger one diagnostic
}
