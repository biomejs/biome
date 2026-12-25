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

interface Named {
    name: string;
}
interface Extended extends Named {}

declare function label(fn: () => Extended): string | undefined;
declare function label(fn: () => number): string;

export const a5 = label(() => 1)?.length;

interface EmptyBase {}
interface EmptyChild extends EmptyBase {}

declare function keep(fn: () => EmptyChild): string | undefined;
declare function keep(fn: () => null): string;

export const a6 = keep(() => null)?.length;

type NamedAlias = { name: string };
interface FromAlias extends NamedAlias {}

declare function tag(fn: () => FromAlias): string | undefined;
declare function tag(fn: () => number): string;

export const a7 = tag(() => 1)?.length;

interface Sized {
    size: number;
}

declare function measure(fn: () => Sized): string | undefined;
declare function measure(fn: () => string): string;
declare const text: () => string;

export const a8 = measure(text)?.length;
