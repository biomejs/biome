import { original as x } from "./local";
x;
type A = { same: number };
type B = { same: number };
declare const both: A | B;
both.same;
declare const a: A;
declare const b: B;
a.same;
b.same;
a["same"];
type Cell<T> = { slot: T };
declare const cell: Cell<number>;
cell.slot;
const spread = { same: 2, ...a };
spread.same;
const outer = { inner: { value: 1 } };
outer;
class Same { run(): void {} }
new Same().run;
{
    class Same { run(): void {} }
    new Same().run;
}
