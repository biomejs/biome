/* should generate diagnostics */

function enumDeclaration() {
	try {
		enum Direction {
			Up,
		}
		console.log(Direction.Up);
	} catch (error) {
		throw error;
	}
}

function typeAliasDeclaration(value: unknown) {
	try {
		type Name = string;
		console.log(value as Name);
	} catch (error) {
		throw error;
	}
}

function interfaceDeclaration(value: unknown) {
	try {
		interface Named {
			name: string;
		}
		console.log(value as Named);
	} catch (error) {
		throw error;
	}
}

function sameNameInParameterType(id: string, onDone: (result: string) => void) {
	try {
		const result = id.toUpperCase();
		onDone(result);
	} catch (error) {
		throw error;
	}
}

function sameNameInReturnType(id: string): (result: string) => void {
	try {
		const result = id;
		return () => console.log(result);
	} catch (error) {
		throw error;
	}
}
