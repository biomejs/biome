/* should generate diagnostics */
// Numeric properties must still trigger diagnostics whether destructured in parameters, locals, or member accesses.
function paramNumericPattern({ a, b }: { a: number; b: number }) {
    return a > b ? a : b;
}

function localNumericPattern(props: { a: number; b: number }) {
    const { a, b } = props;
    return a < b ? a : b;
}

function memberNumericAccess(props: { a: number; b: number }) {
    return props.a > props.b ? props.a : props.b;
}

function computedNumericAccess(props: { a: number; b: number }) {
    return props["a"] < props["b"] ? props["a"] : props["b"];
}

function renamedNumericPattern({ a: left, b: right }: { a: number; b: number }) {
    return left > right ? left : right;
}

function nestedNumericPattern({
    bounds: { minVal, maxVal },
}: { bounds: { minVal: number; maxVal: number } }) {
    return minVal < maxVal ? minVal : maxVal;
}

interface NumericPair {
    x: number;
    y: Number;
}

function interfaceNumericPattern({ x, y }: NumericPair) {
    return x > y ? x : y;
}

type Score = number;
type ScoreRange = {
    low: Score;
    high: Score;
};

function aliasNumericMember(range: ScoreRange) {
    return range.low < range.high ? range.low : range.high;
}

function tupleNumericPattern([left, right]: [number, number]) {
    return left > right ? left : right;
}

type NumericUnary = (value: number) => number;
const clampPositive: NumericUnary = value => value > 0 ? value : 0;

function arrayNumericPattern([first, second]: number[]) {
    return first > second ? first : second;
}

function tupleNumericIndexAccess(pair: [number, number]) {
    return pair[0] < pair[1] ? pair[0] : pair[1];
}

function numericKeyObjectAccess(pair: { 0: number; 1: number }) {
    return pair[0] > pair[1] ? pair[0] : pair[1];
}

function trustworthyConstLiteralObject() {
    const box = { a: 1, b: 2 };
    return box.a > box.b ? box.a : box.b;
}

function spreadOverwrittenObjectLiteral() {
    const { a, b } = { a: "x", b: "y", ...{ a: 1, b: 2 } };
    return a > b ? a : b;
}

function optionalTupleWithDefault([first = 0, second = 0]: [number?, number?]) {
    return first > second ? first : second;
}

function shortNumericDestructuringChain() {
    const base = 1;
    const { a } = { a: base };
    const { b } = { b: a };
    const { c } = { c: b };
    return c > 0 ? c : 0;
}

function intersectionNumericPattern({ a, b }: { a: number } & { b: number }) {
    return a > b ? a : b;
}

function genericArrayNumericPattern([first, second]: Array<number>) {
    return first > second ? first : second;
}

function optionalObjectPropertyWithDefault({ a = 0, b = 0 }: { a?: number; b?: number }) {
    return a > b ? a : b;
}

function decimalIndexTupleNumeric(pair: [number, number]) {
    return pair[0.0] > pair[1.0] ? pair[0.0] : pair[1.0];
}

function restTupleNumericPattern([first, second]: [...number[]]) {
    return first > second ? first : second;
}

function namedRestTupleNumericPattern([first, second]: [...nums: number[]]) {
    return first < second ? first : second;
}

function fixedSpreadTupleNumericElement(tuple: [...[number, number], Date]) {
    return tuple[0] > 0 ? tuple[0] : 0;
}

function dateArrayLengthComparison(dates: Date[]) {
    return dates.length > 0 ? dates.length : 0;
}

function aliasedRequiredNumericMemberDefault(source: { n: number }) {
    const fallback = source.n;
    const { a = fallback, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

function mutableNumericAliasWithWrite() {
    let a = 0;
    a = 1;
    return a > 0 ? a : 0;
}

function aliasedNumericLiteralDefault() {
    const fallback = 0;
    const { a = fallback, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

function defaultProtectedUndefinedObjectLeaf() {
    const { a = 1 } = { a: undefined };
    return a > 0 ? a : 0;
}

function defaultProtectedUndefinedArrayLeaf() {
    const [a = 1] = [undefined];
    return a > 0 ? a : 0;
}

function satisfiesNumericWrappingLiteral() {
    const a = 1 satisfies number;
    return a > 0 ? a : 0;
}

function compoundSubtractAssignNumericAlias() {
    let a = 10;
    a -= 1;
    return a > 0 ? a : 0;
}

function compoundAddAssignNumericAlias() {
    let a = 10;
    a += 2;
    return a > 0 ? a : 0;
}

function unresolvedDirectInitializerWithoutWrites(compute: () => number) {
    const a = compute();
    return a > 0 ? a : 0;
}

function computedProtoOwnNumericDefault({
    nested: { ["__proto__"]: a } = { ["__proto__"]: 1 },
}: {
    nested?: { ["__proto__"]: number };
}) {
    return a > 0 ? a : 0;
}

function computedEscapedProtoOwnNumeric() {
    const { ["__proto__"]: a } = { ["\u005f_proto__"]: 1 };
    return a > 0 ? a : 0;
}

function legacyLookupGetterExplicitOwnNumeric({
    nested: { __lookupGetter__: a = 1 } = { __lookupGetter__: 1 },
}: {
    nested?: { __lookupGetter__?: number };
}) {
    return a > 0 ? a : 0;
}

function directGlobalThisMemberComparison() {
    return globalThis.foo > 0 ? globalThis.foo : 0;
}

function backslashPropertyDoesNotShadowPrecedingNumeric() {
    const { c } = { c: 2, "a\\b": 1 };
    return c > 0 ? c : 0;
}

function legacyOctalNumericProperty() {
    const { "\x01": a } = { "\01": 1 };
    return a > 0 ? a : 0;
}

function emptyTemplateComputedNumericProperty() {
    const { [``]: a } = { [``]: 1 };
    return a > 0 ? a : 0;
}
