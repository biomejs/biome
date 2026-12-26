/* should not generate diagnostics */

function unused<T>() {}
class Empty<T> {}
declare function absent<T>(): void;
function localOnly<T>(): void { let x: T; }

function identity<T>(value: T) { return value; }
const wrap = <T,>(value: T) => ({ value });
function get<T, K extends keyof T>(obj: T, key: K) { return obj[key]; }
function compare<T>(left: T, right: T): boolean { return left === right; }

type Alias<T> = T;
interface Container<T> { value: T; }
type Identity = <T>(input: T) => typeof input;
type Pair = <T>(input: [T, T]) => void;
type Table = <T>(input: { [key: string]: T }) => void;
type Create = <T>() => T[];

declare function recursive<T extends Comparable<T>>(input: T): void;
declare function produce<T>(): T[];
declare function produceTuple<T>(): [T];
declare function produceArray<T>(): Array<T>;
declare function fetch<T>(): Promise<T | null>;
declare function accept<T>(items: Map<string, T>): void;
declare function callback<T>(cb: (item: T) => T): void;

class List<T> { items!: T[]; }
class Items<T> { items!: Array<T>; }
class Stored<T> { constructor(public item: T) {} }
class Box<T> {
    value!: T;
    get() { return this.value; }
}
class Wrapper<T> {
    value!: T;
    get(): T { return this.value; }
}

function shadowed() {
    type ReadonlyArray<T> = { get(): T; put(value: T): void };
    function process<T>(values: ReadonlyArray<T>): void {}
}

function equal<T>(first: T, second = first): boolean { return first === second; }
declare function pair<T>(values: { [K in "left" | "right"]: T }): void;

function same<T>(first: T, { second = first }): boolean { return first === second; }
class Assigned<T> {
    value;
    constructor(value: T) { this.value = value; }
}
class Copied<T> {
    first!: T;
    second? = this.first;
}
function sameRest<T>(first: T, ...[second = first]): boolean { return first === second; }
