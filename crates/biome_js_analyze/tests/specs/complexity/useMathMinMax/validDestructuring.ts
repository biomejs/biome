/* should not generate diagnostics */
// Destructuring Date properties in the function body must suppress the rule just like parameter destructuring.
import type { ExternalContainer } from "./external";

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

function identifierDefaultDate(raw: { a?: unknown }, other: number) {
    const fallback = new Date();
    const { a = fallback } = raw;
    return a > other ? a : other;
}

function intersectionDatePattern({ a, b }: { a: Date } & { b: Date }) {
    return a > b ? a : b;
}

function unionDatePattern({ a, b }: { a: Date; b: Date } | { a: string; b: string }) {
    return a > b ? a : b;
}

function genericArrayDatePattern([first, second]: Array<Date>) {
    return first > second ? first : second;
}

function readonlyGenericArrayDatePattern([first, second]: ReadonlyArray<Date>) {
    return first < second ? first : second;
}

function shorthandNestedObjectDate() {
    const inner = { t: new Date() };
    const outer = { inner };
    const {
        inner: { t },
    } = outer;
    return t > 0 ? t : 0;
}

function explicitNestedObjectDate() {
    const inner = { t: new Date() };
    const outer = { inner: inner };
    const {
        inner: { t },
    } = outer;
    return t < 0 ? t : 0;
}

function optionalObjectPropertyPattern({ a, b }: { a?: number; b?: number }) {
    return a > b ? a : b;
}

interface OptionalBounds {
    low?: number;
    high?: number;
}

function optionalInterfacePropertyAccess(bounds: OptionalBounds) {
    return bounds.low < bounds.high ? bounds.low : bounds.high;
}

function voidZeroDefaultOptionalProperty({ a = void 0, b }: { a?: number; b: number }) {
    return a > b ? a : b;
}

const undefinedAlias = undefined;
function aliasedUndefinedDefaultOptionalProperty({
    a = undefinedAlias,
    b,
}: { a?: number; b: number }) {
    return a > b ? a : b;
}

function decimalIndexTupleDate(pair: [Date, Date]) {
    return pair[0.0] > pair[1.0] ? pair[0.0] : pair[1.0];
}

function exponentIndexTupleDate(pair: [Date, Date]) {
    return pair[0e0] < pair[1e0] ? pair[0e0] : pair[1e0];
}

function restTupleDatePattern([first, second]: [...Date[]]) {
    return first > second ? first : second;
}

function namedRestTupleDatePattern([first, second]: [...dates: Date[]]) {
    return first < second ? first : second;
}

function importedOpaqueContainer({ a, b }: ExternalContainer) {
    return a > b ? a : b;
}

type GenericBox<T> = {
    a: T;
    b: T;
};

function unresolvedGenericContainer({ a, b }: GenericBox<Date>) {
    return a > b ? a : b;
}

let unassignedDefault: number | undefined;
function uninitializedLetDefaultOptionalProperty({
    a = unassignedDefault,
    b,
}: { a?: number; b: number }) {
    return a > b ? a : b;
}

function mutatedConstLiteralObject() {
    const box = { a: 1, b: 2 };
    (box as { a: unknown }).a = new Date();
    return box.a > 0 ? box.a : 0;
}

function aliasedMutatedLiteralContainer() {
    const box = { a: 1 };
    const alias = box;
    (alias as { a: unknown }).a = new Date();
    return box.a > 0 ? box.a : 0;
}

declare function touchContainer(target: unknown): void;
function escapedLiteralContainer() {
    const box = { a: 1 };
    touchContainer(box);
    return box.a > 0 ? box.a : 0;
}

function nonArrayIndexNumericPropertyDate(
    a: { 4294967295: Date },
    b: { 4294967295: Date },
) {
    return a[4294967295] > b[4294967295] ? a[4294967295] : b[4294967295];
}

function fixedSpreadTupleTailDateElement(tuple: [...[number, number], Date]) {
    return tuple[2] > 0 ? tuple[2] : 0;
}

function opaqueSpreadObjectLiteral(extra: { a: Date; b: Date }) {
    const { a, b } = { a: 1, b: 2, ...extra };
    return a > b ? a : b;
}

function optionalParamAsPatternDefault(maybe?: number) {
    const { a = maybe, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

type ScientificBox = {
    "1e-7": Date;
    "0.0000001": number;
};

function mixedScientificPropertyKey(
    { [1e-7]: a }: ScientificBox,
    { [1e-7]: b }: ScientificBox,
) {
    return a > b ? a : b;
}

function selfReferentialLeafDefault({ a = a }) {
    return a > 0 ? a : 0;
}

function selfReferentialEnclosingDefault({ nested: { a } = a }) {
    return a > 0 ? a : 0;
}

function multiHopDestructuredDateChain() {
    const d: Date = new Date(1);
    const { a } = { a: d };
    const { b } = { b: a };
    const { c } = { c: b };
    const { e } = { e: c };
    return e > 0 ? e : 0;
}

function depthExhaustedDestructuredChain(seed: number) {
    const { h1 } = { h1: seed };
    const { h2 } = { h2: h1 };
    const { h3 } = { h3: h2 };
    const { h4 } = { h4: h3 };
    const { h5 } = { h5: h4 };
    const { h6 } = { h6: h5 };
    const { h7 } = { h7: h6 };
    const { h8 } = { h8: h7 };
    const { h9 } = { h9: h8 };
    return h9 > 0 ? h9 : 0;
}

type OversizedNegativeKeyBox = {
    "-3.402823669209385e+38": Date;
};

function oversizedSignedHexPropertyKey(
    left: OversizedNegativeKeyBox,
    right: OversizedNegativeKeyBox,
) {
    return left[-0x100000000000000000000000000000000] >
        right[-0x100000000000000000000000000000000]
        ? left[-0x100000000000000000000000000000000]
        : right[-0x100000000000000000000000000000000];
}

function aliasedOptionalMemberDefault(source: { n?: number }) {
    const fallback = source.n;
    const { a = fallback, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

function referenceBudgetExhaustedContainer() {
    const box = { a: 1 };
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    void (box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a + box.a);
    return box.a > 0 ? box.a : 0;
}

function writeScanBudgetExhaustedDestructuredBinding() {
    const { a } = { a: 1 };
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    return a > 0 ? a : 0;
}

function mutableDateAliasWithWrite(obj: { date: Date }) {
    let a = obj.date;
    a = obj.date;
    return a > 0 ? a : 0;
}

function mutableAliasOverwrittenWithDate(obj: { date: Date }) {
    let a = 0;
    a = obj.date;
    return a > 0 ? a : 0;
}

function directAliasExceedingWriteScanBudget() {
    let a = 0;
    a = 1;
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    void (a + a + a + a + a + a + a + a + a + a);
    return a > 0 ? a : 0;
}

function unresolvedLogicalAliasDefault(maybe?: number) {
    const fallback = maybe ?? undefined;
    const { a = fallback, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

function unresolvedDirectLogicalDefault(maybe?: number) {
    const { a = maybe ?? undefined, b }: { a?: number; b: number } = { b: 1 };
    return a > b ? a : b;
}

function satisfiesNumericWrappingAny(d: any) {
    const a = d satisfies number;
    return a > 0 ? a : 0;
}

function explicitUndefinedObjectLeafWithoutDefault() {
    const { a } = { a: undefined };
    return a > 0 ? a : 0;
}

function explicitUndefinedArrayLeafWithoutDefault() {
    const [a] = [undefined];
    return a > 0 ? a : 0;
}

function compoundAddAssignWithStringMember(source: { label: string }) {
    let a = 0;
    a += source.label;
    return a > 0 ? a : 0;
}

function compoundAddAssignWithUnresolvedCall(getUnknown: () => unknown) {
    let a = 0;
    a += getUnknown();
    return a > 0 ? a : 0;
}

function satisfiesNumericWrappingUnresolvedCall(make: () => any) {
    const a = make() satisfies number;
    return a > 0 ? a : 0;
}

function compoundAddAssignOnUnresolvedAccumulator(text: () => string) {
    let a = text();
    a += 1;
    return a > 0 ? a : 0;
}

function unresolvedGlobalContainerDefault({
    nested: { a, b } = globalThis.fallback,
}: {
    nested?: { a: number; b: number };
}) {
    return a > b ? a : b;
}

function prototypeSetterLiteralDefault({
    nested: { __proto__: a } = { __proto__: 1 },
}: {
    nested?: { __proto__: number };
}) {
    return a > 0 ? a : 0;
}

function quotedEscapedPrototypeSetter() {
    const { "\u005f_proto__": a } = { "\u005f_proto__": 1 };
    return a > 0 ? a : 0;
}

function identifierEscapedPrototypeSetter() {
    const { \u005f_proto__: a } = { \u005f_proto__: 1 };
    return a > 0 ? a : 0;
}

function legacyLookupGetterInheritedDefault({
    nested: { __lookupGetter__: a = 1 } = {},
}: {
    nested?: { __lookupGetter__?: number };
}) {
    return a > 0 ? a : 0;
}

import { externalRecord } from "./external";
function importedValueMemberComparison() {
    return externalRecord.a > externalRecord.b ? externalRecord.a : externalRecord.b;
}

function loneSurrogateKeyDistinctFromReplacementChar() {
    const { ["\uD800"]: a } = {
        "\uD800": new Date(1),
        "\uFFFD": 1,
        "�": 1,
    };
    return a > 0 ? a : 0;
}

function legacyOctalKeyDateExcluded() {
    const { "\01": a } = { "\01": new Date(1) };
    return a > 0 ? a : 0;
}

function taggedTemplateComputedProperty(tag: (s: TemplateStringsArray) => string) {
    const { a } = { a: 1, [tag`a`]: "override" };
    return a > 0 ? a : 0;
}

function emptyTemplateComputedDateProperty() {
    const { [``]: a } = { [``]: new Date(1) };
    return a > 0 ? a : 0;
}

function distinctLegacyOctalAndHexKeysDoNotCollide() {
    const { "\x02": a } = { "\x02": new Date(1), "\01": 1 };
    return a > 0 ? a : 0;
}

function legacyOctalDoesNotCollideWithPlainDigits() {
    const { "01": a } = { "01": new Date(1), "\01": 1 };
    return a > 0 ? a : 0;
}
