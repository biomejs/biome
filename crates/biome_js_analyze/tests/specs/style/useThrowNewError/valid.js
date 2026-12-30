/* should not generate diagnostics */
throw new Error();
new Error();
throw new TypeError();
throw new EvalError();
throw new RangeError();
throw new ReferenceError();
throw new SyntaxError();
throw new URIError();
throw new CustomError();
throw new FooBarBazError();
throw new ABCError();

// Not `FooError` like
throw getError();
// Not `CallExpression`
throw CustomError;
// Not `Identifier` / `MemberExpression`
throw getErrorConstructor()();
// `MemberExpression.computed`
throw lib[Error]();
// `MemberExpression.property` not `Identifier`
throw lib["Error"]();
// Not `FooError` like
throw lib.getError();

// `new` can't be applied to an optional chain
throw Error?.();
throw lib?.Error();
throw lib?.mod.Error();
throw lib?.[mod].Error();
throw lib?.getErrors().Error();
throw lib.mod?.Error();

// Arrow functions, async functions, and generators can't be called with `new`
const ArrowError = (message) => new Error(message);
throw ArrowError("message");
throw (ArrowError)("message");
const ParenthesizedArrowError = ((message) => new Error(message));
throw ParenthesizedArrowError("message");
const AsyncArrowError = async (message) => new Error(message);
throw AsyncArrowError("message");
async function AsyncError() {}
throw AsyncError();
function* GeneratorError() {}
throw GeneratorError();
const AsyncExpressionError = async function () {};
throw AsyncExpressionError();
const GeneratorExpressionError = function* () {};
throw GeneratorExpressionError();
throw HoistedAsyncError();
async function HoistedAsyncError() {}
const selfReference = async function SelfReferenceError() {
	throw SelfReferenceError();
};
export default async function DefaultExportError() {}
throw DefaultExportError();
