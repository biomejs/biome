function f(k) {
	switch (k) {
		case 1:
			function g() {}
			return "one";
		case 2:
			return typeof g;
	}
}

function fAfterSwitch(k) {
	switch (k) {
		case 1:
			function h() {}
			break;
	}
	return typeof h;
}

function fConst(k) {
	switch (k) {
		case 1:
			const x = 1;
			break;
		case 2:
			return typeof x;
	}
}

function fDestructured(k, obj) {
	switch (k) {
		case 1:
			const { a } = obj;
			break;
		case 2:
			return a;
	}
}

function fInSelector() {
	switch (1) {
		case g():
			function g() {
				return 1;
			}
			break;
	}
}

function fSameClauseOnly(k) {
	switch (k) {
		case 1:
			const local = 1;
			return local;
		case 2:
			return 2;
	}
}
