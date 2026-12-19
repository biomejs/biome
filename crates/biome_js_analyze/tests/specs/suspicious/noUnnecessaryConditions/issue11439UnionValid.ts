/* should not generate diagnostics */

declare function choose(fn: () => number | string | undefined): string | undefined;
declare function choose(fn: () => number | string): string;

declare const callback: () => number | string;

export const a1 = choose(callback)?.length;
