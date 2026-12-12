export class Base {
    static m(): void {}
    m(): void {}
    arrow = (): void => {};
}
export const original: number = 1;
export interface Box<T> {
    /** Payload */
    value: T;
    read(): T;
}
export interface Envelope<T> { payload: Box<T>; }
export const literal = { answer: 42 };
export class WithGetter {
    get size(): number { return 42; }
}
export function overloaded(x: number): number;
export function overloaded(x: string): string;
export function overloaded(x: string | number) { return x; }
