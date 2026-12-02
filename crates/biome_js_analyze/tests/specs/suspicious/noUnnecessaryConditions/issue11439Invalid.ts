declare function q(fn: () => 0): string | undefined;
declare function q(fn: () => 1): string;

export const a1 = q(() => 1)?.length;

declare function choose(fn: () => {}): string | undefined;
declare function choose(fn: () => null): string;

export const a2 = choose(() => null)?.length;
