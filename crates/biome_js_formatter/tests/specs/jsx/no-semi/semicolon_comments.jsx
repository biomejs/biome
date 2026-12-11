// A block comment after JSX at the end of a statement prints after the `;`
function A() {
	return (<div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</div> /* broken */);
}
const B = () => (<div>x</div> /* fits */);
const C = <div>y</div> /* before semicolon */;
const C2 = <div>short</div> /* a long comment that goes beyond the line width limit of eighty */;
x = a ? <div>b</div> : (<div>cccccccccccccccccccccccccccccccc dddddddddddddddddddddddddddddddd</div> /* conditional */);
x = a ? b : c ? <div>d</div> : (<div>cccccccccccccccccccccccccccc dddddddddddddddddddddddddddd</div> /* chain */);
x = (cond && <div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</div> /* logical */);
x = (cond ? <div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</div> : <span>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</span> /* both */);

// Line and own-line comments stay in the parentheses that wrap JSX
x = a && (<div>c</div> // logical line
);
x = a ? <div>b</div> : (<div>c</div> // chain line
);
x = a ? (b ? <div>c</div> : <div>d</div> // nested consequent
) : <div>e</div>;
x = a ? <div>b</div> : (
	<div>c</div>
	// own line
);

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
