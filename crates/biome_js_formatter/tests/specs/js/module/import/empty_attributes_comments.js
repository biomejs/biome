// Inline block comments after `with` print before it, others after the `;`
import a from "a" with { /* comment */ };
export * from "b" with { // comment
};
import c from "c" with {
	// comment
}
import d from "d" /* before */ with {};
import e from "e" /* before */ with { /* inside */ };
export * from "f" /* before */ with {};
import g from "g" /* before */ with /* keyword */ {} /* after */;
import h from "h" with { /* first */ // second
};
import i from "i" with { /* multi
line */ };
import j from "j" with {
	/* own line */
};
export { k } from "k" with /* one */ { /* two */ };
import "l" with {};
