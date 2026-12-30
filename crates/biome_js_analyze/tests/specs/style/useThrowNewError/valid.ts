/* should not generate diagnostics */
type ErrorFactory = (message: string) => Error;

const AssertedError = ((message: string) => new Error(message)) as ErrorFactory;
throw AssertedError("message");
const SatisfiesError = ((message: string) => new Error(message)) satisfies ErrorFactory;
throw SatisfiesError("message");
throw lib?.mod!.Error();
