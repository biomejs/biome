/* should not generate diagnostics */
(x || y).aFunction();
[a, b, c].forEach(doSomething);
var a = b;
(x || y).doSomething();
var a = b
;(x || y).doSomething();
var a = b
void (x || y).doSomething();
var a = b;
[1, 2, 3].forEach(console.log);
var a = b
void [1, 2, 3].forEach(console.log);
"abc\
(123)";
var a = (
(123)
);
f(
(x)
);
(
function () {}
)[1];
foo
();
let x = function() {};
   `hello`;
let y = function() {}
y `hello`;
String.raw `Hi
${2+3}!`;
x
.y
z `Valid Test Case`;
f(x
)`Valid Test Case`;
x.
y `Valid Test Case`;
(x
)`Valid Test Case`;
f /* comment */ (x);

foo
/ bar /2;
foo
/ bar / mgy;
foo
/ bar /
gym;
foo
/ bar
/ ygm;
foo
/ bar /GYM;
foo
/ bar / baz;
foo /bar/g;
foo
/denominator/
2;
foo
/ /abc/;
5 / (5
/ 5);
(foo
/ bar)/g;

// Optional chaining
var a = b
  ?.(x || y).doSomething();
var a = b
  ?.[a, b, c].forEach(doSomething);
var a = b?.
  (x || y).doSomething();
var a = b?.
  [a, b, c].forEach(doSomething);

// Class fields
class C1 { field1
[field2]; }
class C2 { field1
*gen() {} }
class C3 { field1 = () => {}
[field2]; }
class C4 { field1 = () => {}
*gen() {} }
class C5 { @decorator
[method]() {} }

// Chains
const value1 = text
	.trim()
	.split("\n")
	[position].toLowerCase()
	.trim();
const value2 = items
	.filter((x) => x)
	[a].map((y) => y)
	[b].filter((z) => z)(foo)(bar)
	.baz();
const value3 = (
	cond
		? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
		: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
)
	[position](x)
	.foo();
foo(bar)
	[key]((x) => x)
	[symbol]((y) => y);
foo[key]((x) => x)
	[symbol]((y) => y)
	[other]((z) => z);
function f() {
	return cy
		.get(".ready")
		// comment
		[position]((a) => a)
		?.[another].foo();
}
const value4 = text
	.trim()
	[position]
	.value = 4;
text
	.trim()
	[position] = 4;
const value5 = foo
	.bar()`baz`
	[position].qux();
const value6 = `${items
	.filter((x) => {
		return x;
	})
	.map((y) => y)} and ${text
	.filter((x) => {
		return x;
	})
	[key]((y) => y)
	.map((z) => z)}
${text
	.filter((x) => {
		return x;
	})
	[key]((y) => y)}`;
items
	.filter((x) => {
		return x;
	})
	.map((y) => y).value = text
	.trim()
	.split("\n")
	.map((z) => z)
	[position].toLowerCase();
class C6 {
	field = text
		.trim()
		[position].toLowerCase();
}
export default text
	.trim()
	[position].toLowerCase();
function g() {
	return `
${rows
	.filter((x) => {
		return x;
	})
	[method]((y) => y)
	.map((z) => z)}
`;
}
