/* should generate diagnostics */

const inFunction = [1, 2, 3];
function checkInFunction() {
	return inFunction.includes(1);
}

const calledTwice = [1, 2, 3];
const exists1 = calledTwice.includes(1);
const exists2 = calledTwice.includes(2);

const inForOf = [1, 2, 3];
for (const a of b) {
	inForOf.includes(1);
}

async function forAwait() {
	const inForAwait = [1, 2, 3];
	for await (const a of b) {
		inForAwait.includes(1);
	}
}

const inFor = [1, 2, 3];
for (let i = 0; i < n; i++) {
	inFor.includes(1);
}

const inForIn = [1, 2, 3];
for (let a in b) {
	inForIn.includes(1);
}

const inWhile = [1, 2, 3];
while (a) {
	inWhile.includes(1);
}

const inDoWhile = [1, 2, 3];
do {
	inDoWhile.includes(1);
} while (a);

const inDoWhileTest = [1, 2, 3];
do {
	// ...
} while (inDoWhileTest.includes(1));

const inGenerator = [1, 2, 3];
function* generator() {
	return inGenerator.includes(1);
}

const inFunctionExpression = [1, 2, 3];
const functionExpression = function () {
	return inFunctionExpression.includes(1);
};

const inArrow = [1, 2, 3];
const arrow = () => inArrow.includes(1);

const inObjectMethod = [1, 2, 3];
const object = {
	b() {
		return inObjectMethod.includes(1);
	},
};

const inClassMethod = [1, 2, 3];
class A {
	b() {
		return inClassMethod.includes(1);
	}
}

const inDefaultParameter = [1, 2, 3];
function defaultParameter(value = inDefaultParameter.includes(1)) {}

const inConstructorParameter = [1, 2, 3];
class WithConstructor {
	constructor(value = inConstructorParameter.includes(1)) {}
}

const inSetterParameter = [1, 2, 3];
const withSetter = {
	set value(value = inSetterParameter.includes(1)) {},
};

const parenthesizedReference = [1, 2, 3];
for (const element of (parenthesizedReference)) {}
function checkParenthesizedReference(value) {
	return (parenthesizedReference).includes(value) || ((parenthesizedReference)).length;
}

const fromSpread = [...bar];
function checkFromSpread() {
	return fromSpread.includes(1);
}
bar.pop();

const nested = [1, 2, 3];
function nestedCalls() {
	const exists = nested.includes(1);
	function isExists(find) {
		return nested.includes(find);
	}
}

function wrap() {
	const shadowed = [1, 2, 3];
	function inner() {
		return shadowed.includes(1);
	}
}

let letArray = [1, 2, 3];
function checkLet() {
	return letArray.includes(1);
}

const usedInForOf = [1, 2, 3];
for (const element of usedInForOf) {
	console.log(element);
}
function checkUsedInForOf(value) {
	return usedInForOf.includes(value);
}

const usedInArraySpread = [1, 2, 3];
const copy = [...usedInArraySpread];
function checkUsedInArraySpread(value) {
	return usedInArraySpread.includes(value);
}

const usedInCallSpread = [1, 2, 3];
call(...usedInCallSpread);
function checkUsedInCallSpread(value) {
	return usedInCallSpread.includes(value);
}

const usedInNewSpread = [1, 2, 3];
new Call(...usedInNewSpread);
function checkUsedInNewSpread(value) {
	return usedInNewSpread.includes(value);
}

const usedLength = [1, 2, 3];
const length = usedLength.length;
function checkUsedLength(value) {
	return usedLength.includes(value);
}

const usedForEach = [1, 2, 3];
usedForEach.forEach((element) => {
	console.log(element);
});
usedForEach.forEach(element => console.log(element));
function checkUsedForEach(value) {
	return usedForEach.includes(value);
}

const uniqueValues = ["a", "b", 'c', `d`, 1, 0x2, -3, 4n, true, false, null, undefined];
for (const element of uniqueValues) {}
function checkUniqueValues(value) {
	return uniqueValues.includes(value);
}

const arrayCall = Array(1, 2);
function checkArrayCall() {
	return arrayCall.includes(1);
}

const arrayNew = new Array(1, 2);
function checkArrayNew() {
	return arrayNew.includes(1);
}

const arrayFrom = Array.from({ length: 1 }, (_, index) => index);
function checkArrayFrom() {
	return arrayFrom.includes(1);
}

const arrayOf = Array.of(1, 2);
function checkArrayOf() {
	return arrayOf.includes(1);
}

const copyWithin = bar.copyWithin();
const fill = bar.fill();
const filter = bar.filter();
const flat = bar.flat();
const flatMap = bar.flatMap();
const map = bar.map();
const reverse = bar.reverse();
const sort = bar.sort();
const splice = bar.splice();
const split = bar.split();
const toArray = bar.toArray();
const toReversed = bar.toReversed();
const toSorted = bar.toSorted();
const toSpliced = bar.toSpliced();
const withMethod = bar.with();
function checkMethods() {
	return (
		copyWithin.includes(1) ||
		fill.includes(1) ||
		filter.includes(1) ||
		flat.includes(1) ||
		flatMap.includes(1) ||
		map.includes(1) ||
		reverse.includes(1) ||
		sort.includes(1) ||
		splice.includes(1) ||
		split.includes(1) ||
		toArray.includes(1) ||
		toReversed.includes(1) ||
		toSorted.includes(1) ||
		toSpliced.includes(1) ||
		withMethod.includes(1)
	);
}

const sliceOfArray = [1, 2, 3].slice();
sliceOfArray.includes(1) || sliceOfArray.includes(2);

const concatOfArray = [1, 2, 3].concat(4);
concatOfArray.includes(1) || concatOfArray.includes(2);

const items = [1, 2, 3];
const sliceOfVariable = items.slice();
sliceOfVariable.includes(1) || sliceOfVariable.includes(2);

const chained = [1, 2, 3].slice(1).concat(4);
chained.includes(1) || chained.includes(2);

const wrapped = _([1, 2, 3]);
const mapOfWrapped = wrapped.map((value) => value);
function checkMapOfWrapped() {
	return mapOfWrapped.includes(1);
}

const withComments = /* before */ [1, 2, 3] /* after */;
function checkWithComments() {
	return withComments /* object */ . /* dot */ includes /* name */ (1);
}

const parenthesized = ([1, 2, 3]);
function checkParenthesized() {
	return parenthesized.includes(1);
}

// The fix isn't offered because `Set` refers to a local variable.
function localSet(Set) {
	const withLocalSet = [1, 2, 3];
	return () => withLocalSet.includes(1);
}

function varArray(other) {
	var list = [1, 2, 3];
	return () => list.includes(other);
}

// The fix isn't offered because the array is used inside its own value.
const selfReference = items.map((item) => ({
	onClick: () => selfReference.includes(item),
}));

const inRestParameter = [1, 2];
function restParameter(...[value = inRestParameter.includes(1)]) {}

const parenthesizedCallee = [1, 2];
const checkParenthesizedCallee = () => (parenthesizedCallee.includes)(1);

const globalThisArray = globalThis.Array.of(1, 2);
const checkGlobalThisArray = () => globalThisArray.includes(1);

const escapedItems = ["a\n", "it\x27s", "\\"];
for (const item of escapedItems) {
	escapedItems.includes(item);
}

// Parentheses end the optional chain.
const endedChain = (bar?.list).map((value) => value);
const checkEndedChain = (value) => endedChain.includes(value);
