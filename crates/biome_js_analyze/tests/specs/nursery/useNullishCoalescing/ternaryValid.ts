/* should not generate diagnostics */

// Already using `??`
declare const x: string | null;
const a = x ?? 'default';

// Non-nullish comparison
declare const b: number;
const c = b > 0 ? b : 1;

// Mismatched consequent
declare const d: string | null;
const e = d !== null ? 'something_else' : 'fallback';

// Non-nullish literal comparison
declare const f: string;
const g = f === 'foo' ? f : 'bar';

// `typeof` check
declare const t: string | null;
const h = typeof t === 'string' ? t : 'default';

// Different variables in test and branches
declare const p: string | null;
declare const q: string;
const i = p !== null ? q : 'default';

// Mismatched (loose)
declare const m: string | null;
declare const n: string;
const j = m != null ? n : 'default';

// Compound with different variables
declare const s1: string | null;
declare const s2: string | null;
const k = s1 !== null && s2 !== undefined ? s1 : 'default';

// Optional property that also accepts `null`
interface UserInput { fruits?: string[] | null }
declare const userInput: UserInput;
const l = userInput.fruits === null ? [] : userInput.fruits;

// Strict check that misses a nullish variant
declare const nu: string | null | undefined;
const m1 = nu !== null ? nu : 'default';
const m2 = nu === undefined ? 'default' : nu;

declare const ss1: string | undefined;
const m3 = ss1 !== null ? ss1 : 'default';
const m4 = ss1 === null ? 'default' : ss1;

declare const ss2: string | null;
const m5 = ss2 !== undefined ? ss2 : 'default';
const m6 = ss2 === undefined ? 'default' : ss2;

// `void` acts as undefined
declare const ss7: string | void;
const m7 = ss7 !== null ? ss7 : 'default';

// Compound check of the same literal twice
declare const cp1: string | null | undefined;
const m8 = cp1 !== null && cp1 !== null ? cp1 : 'default';

// Call in the subject
declare function maybeLater(): string | null | undefined;
const m9 = maybeLater() === null ? 'default' : maybeLater();

declare function foo(): string | null;
const m10 = foo() !== null ? foo() : 'default';

declare class Bar { value: string | null }
const m11 = new Bar().value !== null ? new Bar().value : 'default';

// `!=` under `||` and `==` under `&&`
declare const loose: string | null | undefined;
const m12 = loose != null || loose != undefined ? loose : 'default';
const m13 = loose == null && loose == undefined ? 'default' : loose;

// Compound side comparing two nullish values
const m14 = null === null || loose === undefined ? 'default' : loose;
const m15 = loose !== undefined && undefined != null ? loose : 'default';

// Compound with a different value
declare const other: string | null;
const m16 = loose !== null && other !== undefined ? loose : 'default';

// The test and the branch read different values
declare const pair: { a: string; b: string } | null;
declare const key1: 'a' | 'b';
declare const key2: 'a' | 'b';
declare const strings: (string | null)[];
declare const factory: { f(): { a: string | null } };
const m17 = pair?.a != null ? pair.b : 'z';
const m18 = pair?.[key1] != null ? pair[key2] : 'z';
const m19 = strings[0] != null ? strings[1] : 'z';
const m20 = factory.f().a != null ? factory.f().a : 'z';

// Inverted branches
declare const w: string | null;
const m21 = w !== null ? 'default' : w;
const m22 = w === null ? w : 'default';

// The test and the branch read different parts of the same value
declare const o3: { a: string } | null;
declare const o4: { a: { b: string } | null };
declare const p1: { a: string | null };
declare const p2: { a: string | null };
declare const idx: (string | null)[];
declare let position: number;
const m23 = o3 != null ? o3.a : 'z';
const m24 = o4.a != null ? o4.a.b : 'z';
const m25 = p1.a != null ? p2.a : 'z';
const m26 = idx[position++] != null ? idx[position++] : 'z';

export async function awaited(pr: Promise<string | null>) {
	return (await pr) != null ? await pr : 'z';
}

// Strict compounds that don't check for a missing value
declare const s3: string | null | undefined;
declare const fb: string;
const m27 = s3 !== null || s3 !== undefined ? s3 : fb;
const m28 = s3 === null && s3 === undefined ? fb : s3;
const m29 = s3 !== null && s3 !== undefined && s3 !== 'a' ? s3 : fb;

// Private name and string key are different properties
class PrivateNames {
	#p: string | null = null;

	compare() {
		return this.#p != null ? this['#p'] : 'default';
	}
}

// `void 0` is not recognized as `undefined`
declare const voided: string | undefined;
const m30 = voided !== void 0 ? voided : 'default';

// `undefined` shadowed by a parameter
export function shadowedUndefined(undefined: string, shadowedValue: string | undefined) {
	return shadowedValue !== undefined ? shadowedValue : 'default';
}

// The branch reads the key without `?.`, which throws when `entry` is nullish
declare const lookup: Record<string, string | undefined>;
declare const entry: { name: string } | null;
const m32 = lookup[entry?.name] != null ? lookup[entry.name] : 'default';

// An escape in a name is decoded, but a backslash in a string key is part of the key
declare const escapedKeys: { a: string | null; '\\u0061': string | null };
const m33 = escapedKeys.\u0061 != null ? escapedKeys['\\u0061'] : 'default';

// Strict check on `any` or `unknown`
declare const anyValue: any;
const m34 = anyValue !== null ? anyValue : 'default';

declare const unknownValue: unknown;
const m35 = unknownValue === undefined ? 'default' : unknownValue;

// `undefined` shadowed by a parameter, behind a type assertion
export function shadowedWrappedUndefined(undefined: string, shadowedValue: string | undefined) {
	return shadowedValue !== (undefined as string) ? shadowedValue : 'default';
}
