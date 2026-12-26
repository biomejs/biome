// should generate diagnostics
function create<T = number>() {}
create<number>();

function pair<T = number, U = string>() {}
pair<boolean, string>();
pair<number>();

function tag<T = number>(parts: TemplateStringsArray) {}
tag<number>`text`;

class Box<T = number> {}
new Box<number>();
class Child extends Box<number> {}
function read(box: Box<number>) {}

interface Item<T = string> {}
class Impl implements Item<string> {}
interface Other extends Item<string> {}

type Result<T = boolean> = { value: T };
type Flag = Result<boolean>;

type Conditional = Box<number>extends object ? 1 : 0;

interface Factory {
    new<T = number>(): object;
}
declare const make: Factory;
new make<number>();

pair<number, string>();
function triple<T, U = number, V = boolean>() {}
triple<string, number, boolean>();
