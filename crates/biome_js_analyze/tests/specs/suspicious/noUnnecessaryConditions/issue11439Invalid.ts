declare function q(fn: () => 0): string | undefined;
declare function q(fn: () => 1): string;

export const a1 = q(() => 1)?.length;

declare function choose(fn: () => {}): string | undefined;
declare function choose(fn: () => null): string;

export const a2 = choose(() => null)?.length;

declare function pick(fn: () => number): string | undefined;
declare function pick(fn: () => number | string): string;

declare const callback: () => number | string;

export const a3 = pick(callback)?.length;

interface Empty {}

declare function wrap(fn: () => Empty): string | undefined;
declare function wrap(fn: () => null): string;

export const a4 = wrap(() => null)?.length;
