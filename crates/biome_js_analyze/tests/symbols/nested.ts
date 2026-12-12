import { type RenamedBox as Box } from "./derived";
import { type Envelope, overloaded, literal, WithGetter } from "./base";
import { Derived, Override } from "./derived";

declare function text(): Box<string>;
declare function count(): Box<number>;
declare function wrap(): Envelope<number>;
text;
count;
wrap;
literal.answer;
const a = { n: 1 };
const b = { n: 1 };
a.n;
b.n;
new Derived().m;
new Override().m;
Derived.m;
new WithGetter().size;
overloaded;
declare const promise: Promise<number>;
promise.then;
interface Methods {
    get(i: number): string;
    get(i: string): number;
}
declare const methods: Methods;
methods.get;
declare const partial: Box<string> | Missing;
partial.value;
declare const recursive: Recursive;
interface Recursive extends Recursive {}
recursive.nope;
