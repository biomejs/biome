/* should not generate diagnostics */

const literal = [1, 2, 3, 4];
const arrayOf = Array.of(1, 2, 3, 4);
const fromLength = Array.from({ length: 4 }, (_, index) => index);
const fromArray = Array.from([1, 2, 3, 4]);
const fromArrayWithSpread = Array.from([1, 2, 3, 4, ...bar]);
const fromSpread = Array.from(...bar);
const fromString = Array.from("test");
const arrayCall = Array(4);
const arrayCallSpread = Array(...bar);
const arrayCallItems = Array(1, 2, 3, 4);
const arrayNew = new Array(4);
const arrayNewSpread = new Array(...bar);
const tooLong = Array(4294967296);
const fractional = Array(5.5);
const mapped = bar.map((value) => value);
const arrayOfSpread = Array.of(...bar);
const literalWithSpread = [1, 2, 3, 4, ...bar];
const fromIterable = Array.from({
	length: 5,
	*[Symbol.iterator]() {
		yield 1;
	},
});
const fromTooLong = Array.from({ length: 4294967296 }, (_, index) => index);
const fromObjectSpread = Array.from({ ...source }, (_, index) => index);
const fromComputedLength = Array.from({ [length]: 5 }, (_, index) => index);
const fromSize = Array.from({ size: 5 }, (_, index) => index);
const unknownLength = Array(object.length);

// Calculated numbers are not evaluated.
const calculated = Array(2 + 3);
const calculatedLength = Array.from({ length: 2 + 3 });

function check() {
	return (
		literal.includes(1) ||
		arrayOf.includes(1) ||
		fromLength.includes(1) ||
		fromArray.includes(1) ||
		fromArrayWithSpread.includes(1) ||
		fromSpread.includes(1) ||
		fromString.includes("t") ||
		arrayCall.includes(1) ||
		arrayCallSpread.includes(1) ||
		arrayCallItems.includes(1) ||
		arrayNew.includes(1) ||
		arrayNewSpread.includes(1) ||
		tooLong.includes(1) ||
		fractional.includes(1) ||
		mapped.includes(1) ||
		arrayOfSpread.includes(1) ||
		literalWithSpread.includes(1) ||
		fromIterable.includes(1) ||
		fromTooLong.includes(1) ||
		fromObjectSpread.includes(1) ||
		fromComputedLength.includes(1) ||
		fromSize.includes(1) ||
		unknownLength.includes(1) ||
		calculated.includes(1) ||
		calculatedLength.includes(1)
	);
}
