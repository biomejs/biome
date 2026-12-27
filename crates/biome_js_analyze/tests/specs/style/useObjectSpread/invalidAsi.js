// should generate diagnostics
"use strict"
Object.assign({}, afterDirective)

const f = (x) => x
const result = f
Object.assign({}, { a: 1 });

const fn = function () {}
globalThis.Object.assign({}, afterFunctionExpression)

foo
// comment
Object.assign({}, afterComment)

foo
Object.assign({}, memberObject).bar()

foo
Object.assign({}, sequence), 2

if (cond) foo
Object.assign({}, afterUnbracedIf)

function nested() {
	foo
	Object.assign({}, insideFunction)
}

foo
Object.assign({}, trailingComment) // comment

foo /* multiline
*/ Object.assign({}, afterMultilineComment)

switch (value) {
	case 1:
		foo
		Object.assign({}, insideCase)
}
