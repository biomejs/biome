/* should not generate diagnostics */

const isSet = new Set([1, 2, 3]);
function checkIsSet() {
	return isSet.has(1);
}

const calledOnce = [1, 2, 3];
const existsOnce = calledOnce.includes(1);

while (a) {
	const insideLoop = [1, 2, 3];
	const exists = insideLoop.includes(1);
}

const iife = [1, 2, 3];
(() => {})(iife.includes(1));

notDeclared = [1, 2, 3];
function checkNotDeclared() {
	return notDeclared.includes(1);
}

const literalExists = [1, 2, 3].includes(1);

const noIncludes = [1, 2, 3];

const notCalled = [1, 2, 3];
function checkNotCalled() {
	return notCalled.includes;
}

const passedAsArgument = [1, 2, 3];
function checkPassedAsArgument() {
	return includes(passedAsArgument) || bar.includes(passedAsArgument);
}

const computedMember = [1, 2, 3];
function checkComputedMember() {
	return computedMember[includes](1);
}

const indexOf = [1, 2, 3];
function checkIndexOf() {
	return indexOf.indexOf(1) !== -1;
}

const assignedLength = [1, 2, 3];
function checkAssignedLength() {
	assignedLength.includes(1);
	assignedLength.length = 1;
}

const duplicates = [1, 1, 2];
for (const element of duplicates) {}
function checkDuplicates(value) {
	return duplicates.includes(value);
}

const duplicateNumbers = [1, 1.0];
for (const element of duplicateNumbers) {}
function checkDuplicateNumbers(value) {
	return duplicateNumbers.includes(value);
}

const duplicateStrings = ["a", 'a'];
for (const element of duplicateStrings) {}
function checkDuplicateStrings(value) {
	return duplicateStrings.includes(value);
}

const duplicateTemplates = ["a", `a`];
for (const element of duplicateTemplates) {}
function checkDuplicateTemplates(value) {
	return duplicateTemplates.includes(value);
}

const duplicateBigInts = [1n, 0x1n];
for (const element of duplicateBigInts) {}
function checkDuplicateBigInts(value) {
	return duplicateBigInts.includes(value);
}

const escapedStrings = ["a", "\x61"];
for (const element of escapedStrings) {}
function checkEscapedStrings(value) {
	return escapedStrings.includes(value);
}

const notANumber = [NaN, NaN];
for (const element of notANumber) {}
function checkNotANumber(value) {
	return notANumber.includes(value);
}

const negativeZero = [0, -0];
for (const element of negativeZero) {}
function checkNegativeZero(value) {
	return negativeZero.includes(value);
}

const duplicatesLength = [1, 1, 2];
const duplicatesLengthValue = duplicatesLength.length;
function checkDuplicatesLength(value) {
	return duplicatesLength.includes(value);
}

const computedLength = [1, 2, 3];
computedLength["length"];
function checkComputedLength(value) {
	return computedLength.includes(value);
}

const duplicatesCallSpread = [1, 1, 2];
call(...duplicatesCallSpread);
function checkDuplicatesCallSpread(value) {
	return duplicatesCallSpread.includes(value);
}

const duplicatesForEach = [1, 1, 2];
duplicatesForEach.forEach((element) => {});
function checkDuplicatesForEach(value) {
	return duplicatesForEach.includes(value);
}

const onlyNegativeZero = [-0];
const onlyNegativeZeroCopy = [...onlyNegativeZero];
function checkOnlyNegativeZero(value) {
	return onlyNegativeZero.includes(value);
}

const value = 1;
const variables = [value, value];
for (const element of variables) {}
function checkVariables(value) {
	return variables.includes(value);
}

const withHole = [1, , 2];
for (const element of withHole) {}
function checkWithHole(value) {
	return withHole.includes(value);
}

const withSpread = [...bar];
for (const element of withSpread) {}
function checkWithSpread(value) {
	return withSpread.includes(value);
}

const notLiteral = Array.of(1, 2, 3);
for (const element of notLiteral) {}
function checkNotLiteral(value) {
	return notLiteral.includes(value);
}

const indexed = [1, 2, 3];
console.log(indexed[0]);
function checkIndexed(value) {
	return indexed.includes(value);
}

function indexedInCallback(a, b, c) {
	const single = [a];
	return c.map((i) => b.includes(single[i]));
}

const objectSpread = [1, 2, 3];
const spreadObject = { ...objectSpread };
function checkObjectSpread(value) {
	return objectSpread.includes(value);
}

const forEachWithIndex = [1, 2, 3];
forEachWithIndex.forEach((element, index) => {});
function checkForEachWithIndex(value) {
	return forEachWithIndex.includes(value);
}

const forEachWithRest = [1, 2, 3];
forEachWithRest.forEach((...elements) => {});
function checkForEachWithRest(value) {
	return forEachWithRest.includes(value);
}

const forEachWithFunction = [1, 2, 3];
forEachWithFunction.forEach(function (element) {
	console.log(arguments[1]);
});
function checkForEachWithFunction(value) {
	return forEachWithFunction.includes(value);
}

const forEachWithCallback = [1, 2, 3];
forEachWithCallback.forEach(callback);
function checkForEachWithCallback(value) {
	return forEachWithCallback.includes(value);
}

const deletedLength = [1, 2, 3];
delete deletedLength.length;
function checkDeletedLength(value) {
	return deletedLength.includes(value);
}

const incrementedLength = [1, 2, 3];
incrementedLength.length++;
function checkIncrementedLength(value) {
	return incrementedLength.includes(value);
}

const forInLength = [1, 2, 3];
for (forInLength.length in object) {}
function checkForInLength(value) {
	return forInLength.includes(value);
}

const forOfLength = [1, 2, 3];
for (forOfLength.length of values) {}
function checkForOfLength(value) {
	return forOfLength.includes(value);
}

const destructuredLength = [1, 2, 3];
({ length: destructuredLength.length } = object);
({ length: destructuredLength.length = 0 } = object);
({ ...destructuredLength.length } = object);
[...destructuredLength.length] = values;
function checkDestructuredLength(value) {
	return destructuredLength.includes(value);
}

const calledLength = [1, 2, 3];
function checkCalledLength() {
	calledLength.length();
	return calledLength.includes(1);
}

const onceWithSpread = [1, 2, 3];
const onceWithSpreadCopy = [...onceWithSpread];
const onceWithSpreadExists = onceWithSpread.includes(1);

const onceWithLength = [1, 2, 3];
const onceWithLengthValue = onceWithLength.length;
const onceWithLengthExists = onceWithLength.includes(1);

const returned = [1, 2, 3];
function checkReturned() {
	if (returned.includes(1)) {
	}
	return returned;
}

var redeclared = [1, 2, 3];
var redeclared = [4, 5, 6];
function checkRedeclared() {
	return redeclared.includes(1);
}

const notArray = bar;
function checkNotArray() {
	return notArray.includes(1);
}

const noArguments = [1, 2, 3];
const twoArguments = [1, 2, 3];
const spreadArgument = [1, 2, 3];
function checkArguments() {
	return (
		noArguments.includes() ||
		twoArguments.includes(1, 1) ||
		spreadArgument.includes(...[1])
	);
}

const optionalMember = [1, 2, 3];
const optionalCall = [1, 2, 3];
const optionalBoth = [1, 2, 3];
function checkOptional() {
	return (
		optionalMember?.includes(1) ||
		optionalCall.includes?.(1) ||
		optionalBoth?.includes?.(1)
	);
}

function differentScope() {
	const scoped = [1, 2, 3];
}
function differentScope2() {
	return scoped.includes(1);
}

export const exported = [1, 2, 3];
function checkExported() {
	return exported.includes(1);
}

const exportedLater = [1, 2, 3];
export { exportedLater };
function checkExportedLater() {
	return exportedLater.includes(1);
}

const exportedRenamed = [1, 2, 3];
export { exportedRenamed as renamed };
function checkExportedRenamed() {
	return exportedRenamed.includes(1);
}

const exportedDefault = [1, 2, 3];
export default exportedDefault;
function checkExportedDefault() {
	return exportedDefault.includes(1);
}

const assignedToModule = [1, 2, 3];
module.exports.foo = assignedToModule;
function checkAssignedToModule() {
	return assignedToModule.includes(1);
}

const notArrayCall = NotArray(1, 2);
const notArrayNew = new NotArray(1, 2);
const notArrayFrom = NotArray.from({ length: 1 }, (_, index) => index);
const notArrayOf = NotArray.of(1, 2);
const notListed = Array.notListed();
const computedFrom = Array[from]({ length: 1 });
const stringFrom = Array["from"]({ length: 1 });
const plainOf = of(1, 2);
const notCalledMethod = bar.map;
const newMethod = new bar.map();
const plainMap = map();
const computedMap = bar[map]();
const stringMap = bar["map"]();
const notListedMethod = bar.notListed();
const unknownSlice = bar.slice();
const unknownConcat = bar.concat();
const optionalMap = bar?.map();
const optionalCallMap = bar.map?.();
function checkNotArrays() {
	return (
		notArrayCall.includes(1) ||
		notArrayNew.includes(1) ||
		notArrayFrom.includes(1) ||
		notArrayOf.includes(1) ||
		notListed.includes(1) ||
		computedFrom.includes(1) ||
		stringFrom.includes(1) ||
		plainOf.includes(1) ||
		notCalledMethod.includes(1) ||
		newMethod.includes(1) ||
		plainMap.includes(1) ||
		computedMap.includes(1) ||
		stringMap.includes(1) ||
		notListedMethod.includes(1) ||
		unknownSlice.includes(1) ||
		unknownConcat.includes(1) ||
		optionalMap.includes(1) ||
		optionalCallMap.includes(1)
	);
}

function shadowedArray(Array) {
	const fromShadowed = Array(1, 2);
	return () => fromShadowed.includes(1);
}

const lodash = _.map([1, 2, 3], (value) => value);
function checkLodash() {
	return _.includes(lodash, 1);
}

const stringSlice = "abc".slice();
stringSlice.includes("ab") || stringSlice.includes("bc");

const templateConcat = `abc`.concat("def");
templateConcat.includes("ab") || templateConcat.includes("bc");

let reassigned = [1, 2, 3];
reassigned = "abc";
const sliceOfReassigned = reassigned.slice();
sliceOfReassigned.includes("ab") || sliceOfReassigned.includes("bc");

const [destructured] = ["abc"];
const sliceOfDestructured = destructured.slice();
sliceOfDestructured.includes("ab") || sliceOfDestructured.includes("bc");

const iteratorConcat = Iterator.concat(bar);
iteratorConcat.includes(1) || iteratorConcat.includes(2);

function unknownReceivers(text, node, x) {
	const fromCall = getItems().slice(1);
	const fromProperty = node.title.slice(1);
	const fromTrim = text.trim().slice(1);
	const fromString = String(x).slice(1);
	const fromChainedSlice = text.slice(1).slice(1);
	const fromChainedConcat = "xyz".concat(x).slice(1);
	for (const c of ["YZ", "X"]) {
		fromCall.includes(c);
		fromProperty.includes(c);
		fromTrim.includes(c);
		fromString.includes(c);
		fromChainedSlice.includes(c);
		fromChainedConcat.includes(c);
	}
}

const circularA = circularB.slice();
const circularB = circularA.slice();
circularA.includes(1) || circularA.includes(2);

const destructuredArray = [[1, 2, 3]];
const [first] = destructuredArray;

const inComputedKey = [1, 2, 3];
class WithComputedKey {
	[inComputedKey.includes(1)]() {}
}

const parenthesizedAssignment = [1, 2, 3];
(parenthesizedAssignment).length = 1;
function checkParenthesizedAssignment(value) {
	return parenthesizedAssignment.includes(value);
}

const parenthesizedCalledLength = [1, 2, 3];
(parenthesizedCalledLength.length)();
function checkParenthesizedCalledLength(value) {
	return parenthesizedCalledLength.includes(value);
}

const separators = [1_000, 1000];
for (const element of separators) {}
function checkSeparators(value) {
	return separators.includes(value);
}

const negativeDuplicates = [-1, -1];
for (const element of negativeDuplicates) {}
function checkNegativeDuplicates(value) {
	return negativeDuplicates.includes(value);
}

function redeclaredParameter(list, useDefault) {
	if (useDefault) {
		var list = ["a"];
	}
	return (value) => list.includes(value);
}

function redeclaredDefaultParameter(list = "abc") {
	var list = ["a"];
	return (value) => list.includes(value);
}

const redeclaredDestructuredParameter = ({ list }) => {
	var list = ["a"];
	return (value) => list.includes(value);
};

const escapedSurrogates = ["\uD83D\uDE00", "😀"];
for (const element of escapedSurrogates) {}
function checkEscapedSurrogates(value) {
	return escapedSurrogates.includes(value);
}

const taggedTemplates = [tag`a`, tag`b`];
for (const element of taggedTemplates) {}
function checkTaggedTemplates(value) {
	return taggedTemplates.includes(value);
}

const optionalChain = bar?.list.map((value) => value);
const optionalChainCall = bar?.map((value) => value).filter((value) => value);
const optionalChainParenthesized = (bar?.().map((value) => value));
const optionalChainComputed = bar?.[0].map((value) => value);
function checkOptionalChains(value) {
	return (
		optionalChain.includes(value) ||
		optionalChainCall.includes(value) ||
		optionalChainParenthesized.includes(value) ||
		optionalChainComputed.includes(value)
	);
}
