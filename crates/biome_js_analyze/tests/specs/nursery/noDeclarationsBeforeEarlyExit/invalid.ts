/* should generate diagnostics */
function typeAnnotation(bar: boolean) {
	const result: number = 1;
	if (!bar) {
		return;
	}
	console.log(result);
}

function typeQueryAfterGuard(bar: boolean) {
	const result = getResult();
	if (!bar) {
		return;
	}
	let value: typeof result = result;
}

namespace Example {
	const result = 1;
	if (!ready) {
		throw new Error();
	}
	console.log(result);
}
