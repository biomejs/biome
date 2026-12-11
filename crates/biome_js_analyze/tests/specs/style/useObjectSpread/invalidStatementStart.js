// should generate diagnostics
Object.assign({}, firstStatement)

foo;
Object.assign({}, afterSemicolon)

function declaration() {
	Object.assign({}, firstInBody)
}
Object.assign({}, afterFunctionDeclaration)

class Declaration {}
Object.assign({}, afterClassDeclaration)

if (cond)
	Object.assign({}, unbracedIf)
else
	Object.assign({}, unbracedElse)

if (cond) {}
Object.assign({}, afterBlock)

switch (value) {
	case 1:
		Object.assign({}, afterCase)
}

const initializer =
	Object.assign({}, notAStatement)
