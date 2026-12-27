// should not generate diagnostics
const globalRegex = /a/g;
const pathRegex = /^a(.+)$/;

export const withGlobalFlag = (value: string | undefined) => value?.match(globalRegex);
export const withNumber = (value: string | number | undefined) => value?.match(pathRegex);
export const withoutOptionalChaining = (value: string | undefined) => value.match(pathRegex);
