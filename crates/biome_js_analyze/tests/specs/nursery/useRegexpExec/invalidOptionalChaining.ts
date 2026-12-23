const pathRegex = /^a(.+)$/;

export const fromUndefined = (value: string | undefined) => value?.match(pathRegex);
export const fromNull = (value: string | null) => value?.match(pathRegex);
export const fromNullOrUndefined = (value: string | null | undefined) => value?.match(pathRegex);
