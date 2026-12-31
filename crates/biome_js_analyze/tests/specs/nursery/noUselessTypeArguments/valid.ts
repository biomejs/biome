// should not generate diagnostics
function create<T = number>() {}
create();
create<string>();
const specialized = create<number>;

function pair<T = number, U = string>() {}
pair<number, boolean>();
pair<string>();
pair<number, "text">();

function required<T extends string>() {}
required<string>();

class Box<T = number> {}
new Box<string>();
class Child extends Box<string> {}
type Value = Box<42>;

interface Item<T = string> {}
class Impl implements Item<boolean> {}
interface Other extends Item<number> {}

declare const dynamic: any;
dynamic<number>();
missing<number>();

type Result<T = Map<string, string>> = T;
type Different = Result<Map<string, number>>;

type Default = { name: string };
type Container<T = Default> = { content: T };
function shadow() {
    type Default = { count: number };
    type Other = Container<Default>;
}

function option<T = "auto">() {}
option<string>();
option<"manual">();

function flags<T = true>() {}
flags<boolean>();
flags<false>();

function numbers<T = number[]>() {}
numbers<string[]>();

function parent<T = number>() {
    create<T>();
}

declare const api: { get<T = string>(): T };
api.get<number>();

type ReadonlyItem = { readonly x: number };
type WritableItem = { x: number };
type Store<T = ReadonlyItem> = { value: T };
declare const store: Store<WritableItem>;
store.value.x = 1;

function nullable<T = string | null>() {}
nullable<number | null>();
nullable<string | string>();

type ReadonlyTuple = [{ readonly x: number }];
type WritableTuple = [{ x: number }];
type TupleStore<T = ReadonlyTuple> = { value: T };
declare const tuple: TupleStore<WritableTuple>;
tuple.value[0].x = 1;

interface Entry { readonly x: number }
type Collection<T = Entry> = { value: T };
function change() {
    interface Entry { x: number }
    let collection!: Collection<Entry>;
    collection.value.x = 1;
}

declare const maybe: (<T = number>() => void) | null;
maybe?.<string>();
function limit<T = 1_000n>() {}
limit<-1000n>();

interface BaseFactory {
    <T = string>(x: number): T;
    new<T = string>(x: number): { value: T };
}
interface Factory extends BaseFactory {
    <T = number>(x: string): T;
    new<T = number>(x: string): { value: T };
}
declare const factory: Factory;
factory<number>(1);
new factory<number>(1);

type Key = "first";
type Initial = `${Key}`;
type Label<T = Initial> = T;
function secondLabel() {
    type Key = "second";
    type Other = `${Key}`;
    type Second = Label<Other>;
}
