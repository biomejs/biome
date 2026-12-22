/* should not generate diagnostics */
declare const typed: (name: string) => void;
typed("hello");
declare const optional: ((value: string) => string) | undefined;
optional?.("hello");
declare const ctor: new () => object;
new ctor();
function tag(parts: TemplateStringsArray) { return parts[0]; }
tag`hello`;
(() => 1)();
new Map();
new Function("return 1");
declare const unknown: unknown;
if (typeof unknown === "string") { unknown.toUpperCase(); }
function local() {
    interface Function { (): number; }
    const f: Function = () => 1;
    return f();
}
function typedGeneric<T extends () => number>(callback: T) {
    callback();
}
function unconstrained<T>(callback: T) {
    callback();
}
declare const mixedFunction: Function | string;
mixedFunction();
type TypedAlias = () => number;
function aliasedTypedConstraint<T extends TypedAlias>(callback: T) {
    callback();
}
interface Callback extends Function { (): void; }
declare const callbackSubtype: Callback;
callbackSubtype();
callbackSubtype`text`;
interface Constructor extends Function { new (): object; }
declare const constructorSubtype: Constructor;
new constructorSubtype();
constructorSubtype();
interface Returning extends Function { (): object; }
declare const returningSubtype: Returning;
new returningSubtype();
interface InheritedCallback extends Callback {}
declare const inheritedCallback: InheritedCallback;
inheritedCallback();
interface Signature { (): void; }
interface MultipleParents extends Function, Signature {}
declare const multipleParents: MultipleParents;
multipleParents();
type ObjectSignature = { (): void };
interface ObjectParent extends Function, ObjectSignature {}
declare const objectParent: ObjectParent;
objectParent();
interface Overloaded extends Function { (): void; (value: string): string; }
declare const overloaded: Overloaded;
new overloaded();
class Callable extends Function {}
new Callable();
interface GenericCallback<T> extends Function { (): T; }
declare const genericObject: GenericCallback<object>;
new genericObject();
declare const genericVoid: GenericCallback<void>;
genericVoid();
interface InheritedGeneric<T> extends GenericCallback<T> {}
declare const inheritedGenericObject: InheritedGeneric<object>;
new inheritedGenericObject();
declare const subtypeIntersection: Callback & { tag: string };
subtypeIntersection();
declare const typedIntersection: Function & (() => void);
typedIntersection();
declare const returningIntersection: Function & (() => object);
new returningIntersection();
declare const objectIntersection: Function & { (): void };
objectIntersection();
class Constructable {}
declare const constructorIntersection: Function & typeof Constructable;
new constructorIntersection();
constructorIntersection();
declare const builtinConstructorIntersection: Function & typeof Function;
new builtinConstructorIntersection();
declare const subclassIntersection: Callable & (() => void);
subclassIntersection();
interface ConditionalCallback<T> extends Function { (): T extends string ? void : object; }
declare const conditionalObject: ConditionalCallback<number>;
new conditionalObject();
interface DefaultCallback<T = void, U = T> extends Function { (): U; }
declare const defaultObject: DefaultCallback<object>;
new defaultObject();
