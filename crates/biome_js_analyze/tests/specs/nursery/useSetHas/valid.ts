/* should not generate diagnostics */

const castLength = [1, 2, 3];
(castLength.length as number) = 1;
function checkCastLength(value) {
	return castLength.includes(value);
}

const nonNullLength = [1, 2, 3];
nonNullLength.length! = 1;
function checkNonNullLength(value) {
	return nonNullLength.includes(value);
}

const assertedLength = [1, 2, 3];
(<number>assertedLength.length) = 1;
function checkAssertedLength(value) {
	return assertedLength.includes(value);
}

const asConst = ["a", "b"] as const;
function checkAsConst(value) {
	return asConst.includes(value);
}

const typeReference = [1, 2, 3];
type TypeReference = typeof typeReference;
function checkTypeReference(value) {
	return typeReference.includes(value);
}

function f(text) {
	const s = (text.trim() as any).slice(1);
	for (const c of ["YZ", "X"]) {
		if (s.includes(c)) console.log(c);
	}
}
