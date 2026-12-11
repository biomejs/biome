// A blank line before an own-line comment between specifiers is kept
export {
	foo1,

	// comment
	bar1,
} from "mod";
import {
	foo2,

	// comment
	bar2,
} from "mod";
export {
	foo3,

	/* comment */
	bar3,
};
export {
	foo4,

	/* comment */ bar4,
};
export {
	foo5,
	/* a */ // b
	bar5,
};
export {
	foo6,

	// last
};
export {
	foo7,
	// blank line after

	bar7,
};
