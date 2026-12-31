// should not generate diagnostics

try {
	doSomething();
} catch (error) {
	try {
		cleanup();
	} catch (cleanupError) {
		throw new AggregateError([error, cleanupError], "failed.", { cause: error });
	}
	throw error;
}

try {
	doSomething();
} catch (error) {
	throw new AggregateError([error, cleanupError], "something failed.", { cause: error });
}

try {
	doSomething();
} catch (error) {
	throw new CustomError("code1", "extra description", { cause: error });
}

try {
	doSomething();
} catch (err) {
	throw new CustomError({ cause: err });
}

try {
	doSomething();
} catch (err) {
	throw new CustomError("message", { unrelated: true }, { cause: err }, "code");
}

class ErrorWithCode extends Error {
	constructor(message, code, options) {
		super(message, options);
		this.code = code;
	}
}

class ErrorWithTrailingCode extends Error {
	constructor(message, options, code) {
		super(message, options);
		this.code = code;
	}
}

class ErrorWithStatus extends Error {
	constructor(message, code, status, options) {
		super(message, options);
		this.code = code;
		this.status = status;
	}
}

try {
	doSomething();
} catch (err) {
	throw new ErrorWithCode("Something went wrong", "E_CODE", { cause: err });
}

try {
	doSomething();
} catch (err) {
	throw new ErrorWithTrailingCode("Something went wrong", { cause: err }, "E_CODE");
}

try {
	doSomething();
} catch (err) {
	throw new ErrorWithStatus("Something went wrong", "E_CODE", 500, { cause: err });
}

try {
	doSomething();
} catch (err) {
	throw new ExternalError("Something went wrong", ...details, { cause: err });
}

try {
	doSomething();
} catch (cause) {
	throw new ErrorWithCode("Something went wrong", "E_CODE", { cause });
}

try {
	doSomething();
} catch (err) {
	throw new errors.ErrorWithCode("Something went wrong", "E_CODE", { cause: err });
}

try {
	doSomething();
} catch (err) {
	throw new AggregateError([err], "Something went wrong", { cause: err });
}

try {
	doSomething();
} catch (err) {
	throw new globalThis.Error("Something went wrong", { cause: err });
}
