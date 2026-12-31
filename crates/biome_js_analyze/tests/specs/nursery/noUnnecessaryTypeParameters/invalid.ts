/* should generate diagnostics */

function second<A, B>(a: A, b: B): B {
    return b;
}

function parse<T>(text: string): T {
    return JSON.parse(text) as T;
}

function log<T extends string>(value: T): void {
    const local: T = value;
    console.log(local);
}

function printProperty<T, K extends keyof T>(obj: T, key: K) {
    console.log(obj[key]);
}

const discard = <T,>(item: T) => null;
const consume = function<T>(item: T): void {};
const logger = { log<T>(value: T): void {} };

declare function take<T, U>(input: T, other: U): void;
declare function array<T>(items: T[]): void;
declare function tuple<T>(items: [T, number]): void;
declare function readonlyArray<T>(): readonly T[];
declare function readonlyTuple<T>(): readonly [T];
declare function values<T>(items: ReadonlyArray<T>): number;
declare function test<T>(value: unknown): value is T;

type Callback = <T>(value: T) => void;
type Factory = new <T>() => T;
type Shadowed = <T>(cb: <T>(x: T) => T) => T;

interface Service {
    <T>(value: T): void;
    read<T>(): T;
}

class Box<T> {
    value!: T;
}

declare class Collection<T> {
    add(value: T): void;
    get<U>(): U;
}

class Printer {
    print<T>(value: T): void {}
}

declare function consumeAny<T extends any>(input: T): void;
declare function defaults<T, U = T>(value: U): U;
const Generic = class<T> { value!: T };
declare function singleKey<T>(): { [K in "value"]: T };
function withDefault<T>(value: T, count = 1): void {}
