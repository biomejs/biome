/* should not generate diagnostics */
function methodReturn() {
	return {
		get(): Promise<number> {
			return Promise.resolve(1);
		},
	};
}

const spread = { ...methodReturn() };

if (methodReturn()) {
}

function accessorReturn() {
	return {
		get value(): Promise<number> {
			return Promise.resolve(1);
		},
	};
}

if (accessorReturn()) {
}

function classReturn() {
	return new (class {
		method(): Promise<number> {
			return Promise.resolve(1);
		}
	})();
}

if (classReturn()) {
}
