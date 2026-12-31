/* should generate diagnostics */
var a = b
(x || y).doSomething()

var a = (a || b)
(x || y).doSomething()

var a = (a || b)
(x).doSomething()

var a = b
[a, b, c].forEach(doSomething)

var a = b
    (x || y).doSomething()

var a = b
  [a, b, c].forEach(doSomething)

var a = b // comment
(x || y).doSomething()

var a = b /* multiline
comment */ (x || y).doSomething()

let x = function() {}
 `hello`

let x = function() {}
x
`hello`

x
.y
z
`Invalid Test Case`

foo
/ bar /gym

foo
/ bar /g

foo
/ bar /g.test(baz)

foo
/bar/gimuygimuygimuy.test(baz)

foo
/bar/s.test(baz)

foo
/bar/d.test(baz)

foo
/bar/v.test(baz)

foo
/bar/is.test(baz)

// Assignments and updates
foo
[bar] = baz

foo
[bar]++

foo
[bar, baz] = qux

// Class fields
class C1 { field1 = obj
[field2]; }

class C2 { field1 = function() {}
[field2]; }

// The bracket isn't indented more than the start of the chain
const value1 = text
.trim()
[a, b].forEach(callback);

// No other line of the chain has the same indentation
const value2 = text
	.trim()
[a, b].forEach(callback);

const value3 = text.trim()
	[a, b].forEach(callback);

// Only `[` can start a line of a chain
const value4 = text
	.trim()
	(a || b).forEach(callback);

// These lines belong to a different chain
const value5 = text
	[a, b].forEach(list
	.trim());

const value6 = text
	[list
	.trim()].forEach();

function f() {
	const value = text
	[a, b]
	.forEach(callback);
}

class C3 {
	field = text
	.trim()
	[field2] = 1
}

const value7 = `${list.map(() => {
	const value = text
	[a, b]
	.forEach(callback);
})}`;
