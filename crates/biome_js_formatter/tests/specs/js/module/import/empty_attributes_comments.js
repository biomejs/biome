// Comments in empty attributes, which are removed, print after the `;`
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
