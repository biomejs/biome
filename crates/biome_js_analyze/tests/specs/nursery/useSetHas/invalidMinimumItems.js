/* should generate diagnostics */

const literal = [1, 2, 3, 4, 5];
const arrayOf = Array.of(1, 2, 3, 4, 5);
const fromLength = Array.from({ length: 5 }, (_, index) => index);
const fromQuotedLength = Array.from({ "length": 5 }, (_, index) => index);
const fromArray = Array.from([1, 2, 3, 4, 5]);
const fromString = Array.from("hello");
const arrayCall = Array(5);
const arrayCallItems = Array(1, 2, 3, 4, 5);
const arrayNew = new Array(5);
const arrayNewItems = new Array(1, 2, 3, 4, 5);

function check() {
	return (
		literal.includes(1) ||
		arrayOf.includes(1) ||
		fromLength.includes(1) ||
		fromQuotedLength.includes(1) ||
		fromArray.includes(1) ||
		fromString.includes("h") ||
		arrayCall.includes(1) ||
		arrayCallItems.includes(1) ||
		arrayNew.includes(1) ||
		arrayNewItems.includes(1)
	);
}
