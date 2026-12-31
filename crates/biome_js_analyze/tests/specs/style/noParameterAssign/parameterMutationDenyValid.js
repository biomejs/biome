// should not generate diagnostics
function copyParamValueToLocalProperty(input) {
	const local = { a: 0, b: 0 };
	local.a = input;
	local["b"] = input;
}

function updateRestArray(...args) {
	args[0] = 1;
}

function updateRestCopies({ ...properties }, [...items]) {
	properties.key = 1;
	items[0] = 1;
}

function updateLocal(input) {
	const { item } = input;
	item.key = 1;
}

const item = {};
item.read = ({ item }) => item.key;

function readKey({ key }, target) {
	const local = {};
	local[key] = target;
}
