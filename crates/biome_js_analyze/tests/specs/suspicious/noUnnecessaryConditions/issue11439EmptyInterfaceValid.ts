/* should not generate diagnostics */

interface Empty {}

declare function choose(fn: () => Empty): string | undefined;
declare function choose(fn: () => number): string;

export const a1 = choose(() => 1)?.length;
