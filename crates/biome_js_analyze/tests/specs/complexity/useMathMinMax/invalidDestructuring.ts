/* should generate diagnostics */
// Numeric properties must still trigger diagnostics whether destructured in parameters, locals, or member accesses.
import type { ExternalNumbers } from "./external";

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

function importedOpaquePattern({ a, b }: ExternalNumbers) {
    return a > b ? a : b;
}

type NumericUnary = (value: number) => number;
const clampPositive: NumericUnary = value => value > 0 ? value : 0;
