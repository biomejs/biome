// A comment after JSX that breaks into parentheses stays with it
function A() {
	return (<div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</div> /* broken */);
}
const B = () => (<div>x</div> /* fits */);
const C = <div>y</div> /* before semicolon */;
