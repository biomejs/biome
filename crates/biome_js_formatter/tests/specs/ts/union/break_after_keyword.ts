// The union stays on one line after the keyword when it fits there
const value1 = thisIsAReallyLongIdentifier as SomeInterface | SomeOtherInterface;
const value2 = thisIsAReallyLongIdentifier satisfies SomeInterface | SomeOtherInterface;
var unionOfDifferentParameterTypes: { (a: number): number } | { (a: string): Date };
const value3 = thisIsAReallyLongIdentifierThatIsLonger as SomeInterface | SomeOtherInterface | Third;

// `as` ends at column 79
const firstItem1 = ______________.items.find((item) => item.type === "item") as string | number;
// `as` ends at column 80: the arguments break instead
const firstItem_1 = ______________.items.find((item) => item.type === "item") as string | number;

// The parentheses break before the union
const foo1 = [abc, def, ghi, jkl, mno, pqr, stu, vwx, yz] as (string | undefined)[];

// Inside other groups
foo(thisIsAReallyLongIdentifierXYZ as SomeInterface | SomeOtherInterface | Third);
const fn1 = () => thisIsAReallyLongIdentifier as SomeInterface | SomeOtherInterface12;
class A { prop = thisIsAReallyLongIdentifier as SomeInterface | SomeOtherInterface12; }
const obj = { key: thisIsAReallyLongIdentifier as SomeInterface | SomeOtherInterface12 };
let x: Map<string, SomeInterfaceLongNameeeeeeeeeeeee | SomeOtherInterfaceLongNameeeeeee> = 1;

// A union in a conditional branch stays on the `?` and `:` lines
type B = T extends "arrow" ? ExcalidrawArrowElement["startBinding"] | ExcalidrawElbowArrowElement["startBinding"] : never;
