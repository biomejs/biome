/* should generate diagnostics */

interface Named {
	id: number;
}

function enumDeclaration() {
	enum Direction {
		Up,
	}
	try {
		enum Direction {
			Down,
		}
		console.log(Direction.Down);
	} catch (error) {
		throw error;
	}
	return Direction.Up;
}

function typeAliasDeclaration(value: unknown) {
	type Name = string;
	try {
		type Name = number;
		console.log(value as Name);
	} catch (error) {
		throw error;
	}
	return value as Name;
}

function outerInterfaceUsed(value: unknown) {
	const named = value as Named;
	try {
		interface Named {
			name: string;
		}
		console.log(value as Named, named);
	} catch (error) {
		throw error;
	}
}

function declaredAsTypeParameter<Name>(value: Name) {
	try {
		type Name = string;
		console.log(value as Name);
	} catch (error) {
		throw error;
	}
}
