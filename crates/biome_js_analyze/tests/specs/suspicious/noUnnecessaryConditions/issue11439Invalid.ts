declare function q(fn: () => 0): string | undefined;
declare function q(fn: () => 1): string;

export const a1 = q(() => 1)?.length;
