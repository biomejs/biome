/* should not generate diagnostics */
const value = 1;
if (check()) {
	throw new Error();
}
console.log(value);
export default function check() {
	return value > 0;
}
