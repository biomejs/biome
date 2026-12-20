/* should not generate diagnostics */
export function methodReturn() {
	return {
		get(): Promise<number> {
			return Promise.resolve(1);
		},
	};
}

export const spreadMethod = { ...methodReturn() };

export function conditional() {
	const result = methodReturn();
	if (result) {
		return 1;
	}
	return 2;
}

export function getterReturn() {
	return {
		get value(): Promise<number> {
			return Promise.resolve(1);
		},
	};
}

export const spreadGetter = { ...getterReturn() };

export function conditionalGetter() {
	if (getterReturn()) {
		return 1;
	}
	return 2;
}

export function classReturn() {
	return class {
		get(): Promise<number> {
			return Promise.resolve(1);
		}
	};
}

export function conditionalClass() {
	if (classReturn()) {
		return 1;
	}
	return 2;
}
