/* should not generate diagnostics */
function shadowedProcess(process, bar) {
	const result = 1;
	if (!bar) {
		process.exit(1);
	}
	console.log(result);
}

function caughtProcessExit(bar) {
	const result = 1;
	if (bar) {
		try {
			process.exit(maybeThrow());
		} catch {
			cleanup();
		}
	}
	console.log(result);
}

function optionalProcessExit(bar) {
	const result = 1;
	if (!bar) {
		process.exit?.(1);
	}
	console.log(result);
}

function usedBeforeGuard(bar) {
	const result = 1;
	console.log(result);
	if (!bar) {
		return;
	}
}

function unused(bar) {
	const result = 1;
	if (!bar) {
		return;
	}
}

function callAcrossStatements(bar) {
	const result = getResult();
	doSomething();
	if (!bar) {
		return;
	}
	console.log(result);
}

function varDeclaration(bar) {
	var result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function destructuring(bar) {
	const { result } = getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

function bothBranchesExit(items) {
	for (const item of items) {
		const result = 1;
		if (!item) {
			continue;
		} else {
			break;
		}
		console.log(result);
	}
}

function switchCaseWithoutBlock(value, bar) {
	switch (value) {
		case 1:
			const result = 1;
			if (!bar) {
				break;
			}
			console.log(result);
	}
}

function usingDeclaration(bar) {
	using result = getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

async function awaitUsingDeclaration(bar) {
	await using result = getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

function usedInCondition() {
	const result = getResult();
	if (!result) {
		return;
	}
	console.log(result);
}

function assignedBeforeGuard(bar) {
	let result;
	result = getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

function usedInExitingBranch(bar) {
	const result = getResult();
	if (!bar) {
		return result;
	}
	console.log(result);
}

function usedInOtherBranch(bar) {
	const result = getResult();
	if (!bar) {
		return;
	} else {
		console.log(result);
	}
	console.log(result);
}

function bothBranchesReturnOrThrow(bar) {
	const result = 1;
	if (!bar) {
		return;
	} else {
		throw new Error();
	}
	console.log(result);
}

function bothBranchesExitAfterCall(bar) {
	const result = 1;
	if (!bar) {
		return;
	} else {
		cleanup();
		throw new Error();
	}
	console.log(result);
}

function everyBranchExits(bar, baz) {
	const result = 1;
	if (!bar) {
		return;
	} else if (baz) {
		throw new Error();
	} else {
		return;
	}
	console.log(result);
}

// The initial value changes a variable that the condition reads.
function popBeforeLength(parts) {
	const last = parts.pop();
	if (parts.length > 0) {
		throw new Error();
	}
	console.log(last);
}

function shiftBeforeLength(parts) {
	const first = parts.shift();
	if (parts.length === 0) {
		return;
	}
	console.log(first);
}

// The condition changes a variable that the initial value reads.
function shiftInCondition(array) {
	const first = array[0];
	if (array.shift()) {
		return;
	}
	console.log(first);
}

// The exiting branch reads the variable that the initial value changes.
function branchReadsChange(array, bar) {
	const last = array.pop();
	if (bar) {
		throw new Error(array.length);
	}
	console.log(last);
}

function assignmentInInitializer() {
	let count = 0;
	const result = (count = getCount());
	if (count > 0) {
		return;
	}
	console.log(result);
}

function incrementInInitializer(items) {
	let index = 0;
	const current = items[index++];
	if (index < items.length) {
		return;
	}
	console.log(current);
}

// The initializer mutates state the guard doesn't read, but the mutation
// must still happen on the early-exit path.
function incrementBeforeUnrelatedGuard(sequence, eligible) {
	const ticket = ++sequence.current;
	if (!eligible) {
		return;
	}
	console.log(ticket);
}

function assignmentBeforeUnrelatedGuard(state, eligible) {
	const ticket = (state.current = nextTicket());
	if (!eligible) {
		return;
	}
	console.log(ticket);
}

function postIncrementBeforeUnrelatedGuard(sequence, eligible) {
	const ticket = sequence.current++;
	if (!eligible) {
		return;
	}
	console.log(ticket);
}

function deleteBeforeUnrelatedGuard(cache, key, eligible) {
	const removed = delete cache[key];
	if (!eligible) {
		return;
	}
	console.log(removed);
}

let outerCount = 0;
function incrementOuterBeforeUnrelatedGuard(eligible) {
	const ticket = ++outerCount;
	if (!eligible) {
		return;
	}
	console.log(ticket);
}

function methodCallsOnSameObject(queue) {
	const next = queue.dequeue();
	if (queue.isEmpty()) {
		return;
	}
	console.log(next);
}

function optionalCallInInitializer(array) {
	const last = array?.pop();
	if (array.length > 0) {
		return;
	}
	console.log(last);
}

function nestedSideEffectInCondition(array) {
	const first = array[0];
	if (array.shift() && array.length > 0) {
		return;
	}
	console.log(first);
}

function sideEffectInLoop(queue) {
	for (let index = 0; index < 10; index++) {
		const item = queue.dequeue();
		if (queue.isEmpty()) {
			break;
		}
		process(item);
	}
}

// React hooks must run on every render.
function HookCall(bar) {
	const value = useMemo(() => compute(), []);
	if (!bar) {
		return null;
	}
	return value;
}

function RefHook(bar) {
	const reference = useRef(null);
	if (!bar) {
		return null;
	}
	return reference;
}

function NamespacedHook(bar) {
	const value = React.useMemo(() => compute(), []);
	if (!bar) {
		return null;
	}
	return value;
}

function CustomHook(bar) {
	const data = useData();
	if (!bar) {
		return null;
	}
	return data;
}

function UseHook(bar) {
	const value = use(promise);
	if (!bar) {
		return null;
	}
	return value;
}

// The `switch` statement can end with `break`.
function switchWithBreak(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				doSomething();
				break;
			default:
				return;
		}
	}
	console.log(result);
}

function switchWithEarlyBreak(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				if (type) break;
				return;
			default:
				return;
		}
	}
	console.log(result);
}

// No case matches when the `switch` statement has no `default` case.
function switchWithoutDefault(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				return;
		}
	}
	console.log(result);
}

function catchContinues(bar) {
	const result = 1;
	if (!bar) {
		try {
			return getValue();
		} catch {}
	}
	console.log(result);
}

function neitherBranchExits(bar) {
	const result = 1;
	if (bar) {
		doSomething();
	} else {
		doSomethingElse();
	}
	console.log(result);
}

function catchLogs(bar) {
	const result = 1;
	if (!bar) {
		try {
			throw new Error();
		} catch (error) {
			console.error(error);
		}
	}
	console.log(result);
}

function loopWithBreak(bar) {
	const result = 1;
	if (!bar) {
		while (condition) {
			break;
		}
	}
	console.log(result);
}

function endlessLoopWithBreak(bar) {
	const result = 1;
	if (!bar) {
		while (true) {
			if (done()) {
				break;
			}
		}
	}
	console.log(result);
}

function breakToInnerLabel(bar) {
	const result = 1;
	if (!bar) {
		inner: {
			break inner;
		}
	}
	console.log(result);
}

function returnInNestedFunction(bar) {
	const result = 1;
	if (!bar) {
		const inner = () => {
			return;
		};
	}
	console.log(result);
}

function unreachable(bar) {
	return;
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

async function awaitInInitializer(bar) {
	const result = await getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

async function nestedAwait(bar) {
	const result = wrap(await getResult());
	if (!bar) {
		return;
	}
	console.log(result);
}

async function conditionalAwait(bar) {
	const result = bar ? await a() : b();
	if (!bar) {
		return;
	}
	console.log(result);
}

function* yieldInInitializer(bar) {
	const result = yield getResult();
	if (!bar) {
		return;
	}
	console.log(result);
}

function* delegatingYield(bar) {
	const result = yield* getResults();
	if (!bar) {
		return;
	}
	console.log(result);
}

function lastCaseIsEmptyBlock(bar, type) {
	const result = 1;
	if (!bar) {
		switch (type) {
			case "a":
				return;
			default:
				break;
			case process.exit(1): {
			}
		}
	}
	console.log(result);
}

// The condition calls a function that reads the variable.
function conditionCallsReader() {
	const value = 1;
	if (isReady()) {
		return "returned";
	}
	return value;
	function isReady() {
		return value > 0;
	}
}

function taggedTemplateCallsReader() {
	const value = 1;
	if (tag`x`) {
		return "returned";
	}
	return value;
	function tag() {
		return value > 0;
	}
}

function statementCallsReader(isReady) {
	const value = 1;
	log();
	if (isReady) {
		return "returned";
	}
	return value;
	function log() {
		console.log(value);
	}
}

function constructorReadsVariable() {
	const value = 1;
	if (new Checker().isReady) {
		return "returned";
	}
	return value;
	function Checker() {
		this.isReady = value > 0;
	}
}

function nestedClosureReadsVariable() {
	const value = 1;
	if (isReady()) {
		return "returned";
	}
	return value;
	function isReady() {
		return [1].some((item) => item === value);
	}
}

function exitingBranchCallsReader(isReady) {
	const value = 1;
	if (isReady) {
		log();
		return "returned";
	}
	return value;
	function log() {
		console.log(value);
	}
}

class Queue {
	drain() {
		const next = this.items.shift();
		if (this.items.length === 0) {
			return;
		}
		handle(next);
	}
}

function falsyLoop(bar) {
	const result = 1;
	if (!bar) {
		while (0) {
			poll();
		}
	}
	console.log(result);
}

// The code after an exit never runs.
function unreachableAfterProcessExit(bar) {
	process.exit(1);
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function unreachableAfterEndlessLoop(bar) {
	while (true) {}
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function unreachableAfterExitingBranches(bar, baz) {
	if (baz) {
		return;
	} else {
		throw new Error();
	}
	const result = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}
