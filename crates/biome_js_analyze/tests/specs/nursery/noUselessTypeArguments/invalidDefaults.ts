// should generate diagnostics
type Labels = Map<string, string>;
type Wrapper<T = Labels> = T;
type Same = Wrapper<Labels>;
type Equivalent = Wrapper<Map<string, string>>;

function values<T = string[]>() {}
values<string[]>();

function option<T = "auto">() {}
option<'auto'>();

function flag<T = true>() {}
flag<true>();

function count<T = 42>() {}
count<42>();

function pick<T = unknown>() {}
pick<unknown>();

function first<T = string>() {}
first</* keep this comment */ string>();
first<string> /* keep this too */ ();

function last<T, U = boolean>() {}
last<number, boolean,>();

const api = { open<T = boolean>() {} };
api.open<boolean>();

const make = <T = string>() => {};
make<string>();

type Default = string;
type Container<T = Default> = { content: T };
type Named = Container<Default>;

declare const Factory: new <T = number>() => object;
new Factory<number>();

interface Choice<T, U = string> {}
type RecordPair = Choice<number, string>;

declare const Base: { new <T = string>(): object };
class Derived extends Base<string> {}

function amount<T = -12n>() {}
amount<-12n>();

function nullable<T = string | null>() {}
nullable<string | null>();
nullable<null | string>();

function fraction<T = 0.5>() {}
fraction<0.5>();

declare const maybe: (<T = number>() => void) | null;
maybe?.<number>();

function limit<T = 1_000n>() {}
limit<1000n>();
