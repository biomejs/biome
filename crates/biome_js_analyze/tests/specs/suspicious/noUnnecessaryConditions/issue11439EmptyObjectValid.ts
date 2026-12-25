/* should not generate diagnostics */

declare function choose(fn: () => {}): string | undefined;
declare function choose(fn: () => number): string;

export const a1 = choose(() => 1)?.length;

declare function pick(fn: () => {}): string | undefined;
declare function pick(fn: () => string): string;

export const a2 = pick(() => "text")?.length;
