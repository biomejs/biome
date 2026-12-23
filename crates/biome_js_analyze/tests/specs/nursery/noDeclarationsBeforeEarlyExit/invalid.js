/* should generate diagnostics */
function processExit(bar) {
	const result = 1;
	if (!bar) {
		process.exit(1);
	}
	console.log(result);
}

function callInitializer(bar) {
	const result = getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

function templateInitializer(bar) {
	const result = `result`;
	if (!bar) {
		return;
	}
	console.log(result);
}

function statementBetween(bar) {
	const result = 1;
	console.log(bar);
	if (!bar) {
		return;
	}
	console.log(result);
}

function returnGuard(bar) {
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function returnWithoutBlock(bar) {
	const result = 1;
	if (!bar) return;
	console.log(result);
}

function throwGuard(bar) {
	const result = 1;
	if (!bar) {
		throw new Error();
	}
	console.log(result);
}

function letWithoutValue(bar) {
	let result;
	if (!bar) {
		return;
	}
	result = getResult();
	console.log(result);
}

function breakGuard(items) {
	for (const item of items) {
		const result = 1;
		if (!item) {
			break;
		}
		console.log(result);
	}
}

function continueGuard(items) {
	for (const item of items) {
		const result = 1;
		if (!item) {
			continue;
		}
		console.log(result);
	}
}

function switchCaseBlock(value, bar) {
	switch (value) {
		case 1: {
			const result = 1;
			if (!bar) {
				break;
			}
			console.log(result);
		}
	}
}

function statementsBeforeExit(bar) {
	const result = 1;
	if (!bar) {
		cleanup();
		return;
	}
	console.log(result);
}

function exitInElse(bar) {
	const result = 1;
	if (bar) {
		console.log(bar);
	} else {
		return;
	}
	console.log(result);
}

function multipleDeclarators(bar) {
	const result = 1, other = 2;
	if (!bar) {
		return;
	}
	console.log(result, other);
}

function memberInitializer(bar) {
	const result = object.result;
	if (!bar) {
		return;
	}
	console.log(result);
}

function newInitializer(bar) {
	const result = new Result();
	if (!bar) {
		return;
	}
	console.log(result);
}

function arraySpread(bar, items) {
	const result = [...items];
	if (!bar) {
		return;
	}
	console.log(result);
}

function objectSpread(bar, object) {
	const result = { ...object };
	if (!bar) {
		return;
	}
	console.log(result);
}

function assignmentInitializer(bar) {
	let source;
	const result = (source = 1);
	if (!bar) {
		return;
	}
	console.log(result);
}

function updateInitializer(bar) {
	let index = 0;
	const result = index++;
	if (!bar) {
		return;
	}
	console.log(result);
}

function commentBefore(bar) {
	// Keep this comment.
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function commentAfterDeclaration(bar) {
	const result = 1; // Keep this comment.
	if (!bar) {
		return;
	}
	console.log(result);
}

function commentAfterGuard(bar) {
	const result = 1;
	if (!bar) return; // Keep this comment.
	console.log(result);
}

function commentBetween(bar) {
	const result = 1;
	// Keep this comment.
	if (!bar) {
		return;
	}
	console.log(result);
}

function elseDoesNotExit(bar) {
	const result = 1;
	if (!bar) {
		return;
	} else {
		console.log(bar);
	}
	console.log(result);
}

// The initial value changes a variable that the condition doesn't use.
function unrelatedSideEffect(bar, parts) {
	const last = parts.pop();
	if (!bar) {
		return;
	}
	console.log(last);
}

// Both use the same variable, but neither changes anything.
function sharedWithoutSideEffect(config) {
	const name = config.name;
	if (config.enabled) {
		return;
	}
	console.log(name);
}

// The condition changes a variable that the initial value doesn't use.
function conditionSideEffect(items) {
	const result = 1;
	if (items.pop()) {
		return;
	}
	console.log(result);
}

// Only `b` is reported, because `a` changes the array the condition reads.
function onlyIndependentDeclarator(array) {
	const a = array.pop(), b = 1;
	if (array.length > 0) {
		return;
	}
	console.log(a, b);
}

// Creating a function doesn't run it.
function closureInitializer(array) {
	const pop = () => array.pop();
	if (array.length > 0) {
		return;
	}
	pop();
}

// `useless` isn't a hook name.
function notAHook(bar) {
	const value = useless();
	if (!bar) {
		return;
	}
	console.log(value);
}

// `compute` isn't a hook name.
function notANamespacedHook(bar) {
	const value = React.compute();
	if (!bar) {
		return;
	}
	console.log(value);
}

function exhaustiveSwitch(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				throw new Error("a");
			default:
				throw new Error("unknown");
		}
	}
	console.log(result);
}

function exhaustiveSwitchOfProcessExit(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				process.exit(1);
			default:
				process.exit(2);
		}
	}
	console.log(result);
}

function tryFinally(bar) {
	const result = 1;
	if (!bar) {
		try {
			return getValue();
		} finally {
			cleanup();
		}
	}
	console.log(result);
}

function endlessWhile(bar) {
	const result = 1;
	if (!bar) {
		while (true) {
			poll();
		}
	}
	console.log(result);
}

function switchInElse(bar, type) {
	const result = 1;
	if (bar) {
		doSomething();
	} else {
		switch (type) {
			case "a":
				return;
			default:
				throw new Error();
		}
	}
	console.log(result);
}

function nestedIfElse(bar, baz) {
	const result = 1;
	if (!bar) {
		if (baz) {
			return;
		} else {
			throw new Error();
		}
	}
	console.log(result);
}

function tryCatchBothThrow(bar) {
	const result = 1;
	if (!bar) {
		try {
			throw new Error("try");
		} catch {
			throw new Error("catch");
		}
	}
	console.log(result);
}

function endlessDoWhile(bar) {
	const result = 1;
	if (!bar) {
		do {
			poll();
		} while (true);
	}
	console.log(result);
}

function endlessFor(bar) {
	const result = 1;
	if (!bar) {
		for (;;) {
			for (const item of items) {
				break;
			}
		}
	}
	console.log(result);
}

function breakToOuterLabel(bar, items) {
	outer: for (const item of items) {
		const result = 1;
		if (!bar) {
			switch (item) {
				default:
					break outer;
			}
		}
		console.log(result);
	}
}

// The `await` belongs to another function.
async function awaitInNestedFunction(bar) {
	const result = async () => await getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

// The `yield` belongs to another function.
function* yieldInNestedFunction(bar) {
	const result = function* () {
		yield getResult();
	};
	if (!bar) {
		return;
	}
	console.log(result);
}

// Only `b` is reported, because `a` uses `await`.
async function onlyDeclaratorWithoutAwait(bar) {
	const a = await getResult(), b = 1;
	if (!bar) {
		return;
	}
	console.log(a, b);
}

// A function reads the variable, but nothing before the early exit calls it.
function uncalledFunction(isReady) {
	const value = 1;
	if (isReady) {
		return "returned";
	}
	return value;
	function log() {
		console.log(value);
	}
}

// A call before the early exit, but no function reads the variable.
function callWithoutReader(isReady) {
	const value = 1;
	log();
	if (isReady) {
		return "returned";
	}
	return value;
}

// A function created after the early exit can't run before it.
function closureAfterGuard(items, input) {
	const value = 1;
	if (!isValid(input)) {
		return;
	}
	items.forEach((item) => use(item, value));
}

// The function that reads the variable is only called after the early exit.
function calledAfterGuard(isReady) {
	const value = 1;
	if (isReady) {
		return "returned";
	}
	log();
	function log() {
		console.log(value);
	}
}

function blankLines(bar) {

	const result = 1;

	if (!bar) {
		return;
	}

	console.log(result);
}

function withoutSemicolons(bar) {
	const result = 1
	if (!bar) return
	console.log(result)
}

class StaticBlock {
	static {
		const result = 1;
		if (!ready) {
			throw new Error();
		}
		console.log(result);
	}
}

// Without a semicolon, the moved declaration would join `(console.log)(result)`.
function withoutSemicolonBeforeParenthesis(bar) {
	const result = 1
	if (!bar) return
	(console.log)(result)
}

function tryCatchFinally(bar) {
	const result = 1;
	if (!bar) {
		try {
			return getValue();
		} catch {
			throw new Error();
		} finally {
			cleanup();
		}
	}
	console.log(result);
}

function endlessForWithTest(bar) {
	const result = 1;
	if (!bar) {
		for (; true; ) {
			poll();
		}
	}
	console.log(result);
}

// A template literal without a tag doesn't call anything.
function untaggedTemplateInCondition(name) {
	const value = 1;
	if (`${name}` === "") {
		return;
	}
	return value;
	function read() {
		return value;
	}
}

// Only `b` is reported. Another initializer in the same statement calls a function that reads `a`.
function sameStatementCallsReader(bar) {
	const a = 1, b = read();
	if (!bar) {
		return;
	}
	console.log(a, b);
	function read() {
		return a + 1;
	}
}
