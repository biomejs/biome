// A comment after JSX that breaks into parentheses stays with it
function A() {
	return (<div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</div> /* broken */);
}
const B = () => (<div>x</div> /* fits */);
const C = <div>y</div> /* before semicolon */;
x = a ? <div>b</div> : (<div>cccccccccccccccccccccccccccccccc dddddddddddddddddddddddddddddddd</div> /* conditional */);
x = a ? b : c ? <div>d</div> : (<div>cccccccccccccccccccccccccccc dddddddddddddddddddddddddddd</div> /* chain */);

// Line comments, and comments after the parentheses, print after the `;`
const D = <div>y</div> // line
;
x = a && <div>c</div> // logical
;
const E = () => <div>c</div> // arrow
;
x = (<div>c</div> /* inside */) // outside
;
x = (<div>c</div>) /* outside */;
x = (<div>cccccccccccccccccccccccccccccccccccc ddddddddddddddddddddddddddddddddddddd</div>) /* outside broken */;
