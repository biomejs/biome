import { Derived, exposed as renamed } from "./derived";
import { original, Base } from "./base";
const left: number = 1;
const right: number = 1;
left;
right;
left;
renamed;
original;
const obj = new Derived();
obj.m;
obj.arrow;
const other: Base = new Base();
other.m;
class Other { m(): void {} }
new Other().m;
declare const ambiguous: Derived | Other;
ambiguous.m;
