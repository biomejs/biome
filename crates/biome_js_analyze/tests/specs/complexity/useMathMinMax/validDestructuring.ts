/* should not generate diagnostics */
// Destructuring Date properties in the function body must suppress the rule just like parameter destructuring.
function localDatePattern(props: { a: Date; b: Date }) {
    const { a, b } = props;
    return a > b ? a : b;
}

function memberDateAccess(props: { a: Date; b: Date }) {
    return props.a > props.b ? props.a : props.b;
}

function computedDateAccess(props: { a: Date; b: Date }) {
    return props["a"] < props["b"] ? props["a"] : props["b"];
}

function paramDatePattern({ a, b }: { a: Date; b: Date }) {
    return a > b ? a : b;
}

function renamedDatePattern(props: { a: Date; b: Date }) {
    const { a: first, b: second } = props;
    return first > second ? first : second;
}

function nestedDatePattern(props: { nested: { start: Date; end: Date } }) {
    const {
        nested: { start, end },
    } = props;
    return start < end ? start : end;
}

interface DateRange {
    start: Date;
    end: Date;
}

function interfaceDateAccess(range: DateRange) {
    return range.start > range.end ? range.start : range.end;
}

type StringBounds = {
    low: string;
    high: string;
};

function aliasStringPattern(bounds: StringBounds) {
    const { low, high } = bounds;
    return low < high ? low : high;
}

function tupleDatePattern(pair: [Date, Date]) {
    const [first, second] = pair;
    return first > second ? first : second;
}

function namedTupleBigintPattern(pair: [first: bigint, second: bigint]) {
    const [first, second] = pair;
    return first < second ? first : second;
}

function literalObjectDatePattern() {
    const { a, b } = { a: new Date(), b: new Date() };
    return a > b ? a : b;
}

function defaultDatePattern(raw: Record<string, unknown>) {
    const { a = new Date(), b = new Date() } = raw;
    return a > b ? a : b;
}

function enclosingDefaultDatePattern(raw: { nested?: { a: unknown; b: unknown } }) {
    const { nested: { a, b } = { a: new Date(), b: new Date() } } = raw;
    return a > b ? a : b;
}

function tupleObjectPatternDate({ 0: first, 1: second }: [Date, Date]) {
    return first > second ? first : second;
}

function tupleNumericIndexDate(pair: [Date, Date]) {
    return pair[0] > pair[1] ? pair[0] : pair[1];
}

function numericKeyObjectDate(pair: { 0: Date; 1: Date }) {
    return pair[0] < pair[1] ? pair[0] : pair[1];
}

function arrayDatePattern([first, second]: Date[]) {
    return first > second ? first : second;
}

interface ExtendedDateRange extends DateRange {}

function inheritedInterfaceDate(range: ExtendedDateRange) {
    return range.start > range.end ? range.start : range.end;
}

interface MergedDateRange {
    start: Date;
    end: Date;
}

interface MergedDateRange {
    label: string;
}

function mergedInterfaceDate(range: MergedDateRange) {
    return range.start > range.end ? range.start : range.end;
}

function shadowedNumberScope() {
    type Number = string;
    type ShadowedScore = Number;
    return (a: ShadowedScore, b: ShadowedScore) => (a > b ? a : b);
}

function optionalTuplePattern([first, second]: [number?, number?]) {
    return first > second ? first : second;
}
