/* should generate diagnostics */

// A single argument that isn't a number creates an array with that one item.
const single = new Array("a");
function check() {
	return single.includes(1);
}
