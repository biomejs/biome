/* should not generate diagnostics */

interface Lengthwise {
    length: number;
}

declare function choose(fn: () => Lengthwise): string | undefined;
declare function choose(fn: () => string): string;
declare const callback: () => string;

export const a1 = choose(callback)?.length;
