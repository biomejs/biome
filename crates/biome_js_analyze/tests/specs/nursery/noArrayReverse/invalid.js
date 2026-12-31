/* should generate diagnostics */

const array = [1, 2, 3];
const items = [1, 2, 3];
let reversed;

reversed = [...array].reverse();
reversed = [...array]?.reverse();
reversed = array.reverse();
reversed = array?.reverse();
reversed = (array.reverse)();
reversed = [...(0, array)].reverse();
reversed = [...a + b].reverse();
reversed = [...new Set(array)].reverse();
reversed = [...a/* keep */].reverse();
reversed = [/* keep */ ...a].reverse();
reversed = ([...array]).reverse();
[...array].reverse();
[...array,].reverse();
foo(array.reverse());
for (const item of items.reverse()) {}
const last = array.reverse()[0];
reversed = array.reverse(), other;
reversed = array /* before */ . /* after */ reverse /* trailing */ ();
class Foo extends Array {
	method() {
		return super.reverse();
	}
}
for (let i = 0; array.reverse(); i++) {}
